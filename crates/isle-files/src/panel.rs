//! The Open and Save panels: Files' browser for another app's FileChooser request, a modal
//! child of the asking window (`p1/structure/files.md` § The Open and Save panels).

use std::{cell::Cell, path::PathBuf, rc::Rc};

use freya::prelude::*;
use isle_ui::{Glyph, colour, field::CheckRow, form::PopUp, text, use_theme};

use isle_app::{Chord, ChordKey, Command, Menu};

use crate::{
    Shared,
    chooser::{Answer, Ask, Kind, SUCCESS},
    interact::{Choosable, Interact},
    list_view::Pick,
    memory::PanelMemory,
    places::{self, Place, Places},
    tab::{self, Live},
    toolbar::icon_button,
    view::View,
    sidebar::Sidebar,
    window::{TabHandle, content, off_thread},
};

/// The panel's sizes from the shipped tokens, which do not change with the appearance.
pub struct Sizes {
    pub open: (f64, f64),
    pub save: (f64, f64),
    pub min: (f64, f64),
}

/// A panel window's size and limits; a zero in `max` leaves that direction free.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub size: (f64, f64),
    pub min: (f64, f64),
    pub max: Option<(f64, f64)>,
}

/// Collapsed Save is as tall as its rows and only widens; the browser takes the size kept for
/// the app, never under the minimum.
pub fn bounds(ask: &Ask, collapsed: bool, kept: Option<(f64, f64)>) -> Bounds {
    let s = sizes();
    if collapsed {
        let h = save_height(ask);
        return Bounds { size: (s.save.0, h), min: (s.save.0, h), max: Some((0., h)) };
    }
    let size = kept.map_or(s.open, |(w, h)| (w.max(s.min.0), h.max(s.min.1)));
    Bounds { size, min: s.min, max: None }
}

/// Save collapsed is only as tall as its rows: the name, Where and the buttons, and the
/// row of formats and choices when the app gives any.
const SAVE_HEIGHT: f64 = 153.;
const OPTIONS_HEIGHT: f64 = 48.;

/// Save collapsed's height for `ask`.
pub fn save_height(ask: &Ask) -> f64 {
    SAVE_HEIGHT + if has_options(ask) { OPTIONS_HEIGHT } else { 0. }
}

/// Whether the panel shows formats or the app's choices.
fn has_options(ask: &Ask) -> bool {
    (!ask.filters.is_empty() && !ask.directory) || !ask.choices.is_empty()
}

pub fn sizes() -> &'static Sizes {
    static SIZES: std::sync::OnceLock<Sizes> = std::sync::OnceLock::new();
    SIZES.get_or_init(|| {
        let theme = isle_tokens::Source::shipped().theme(&isle_tokens::Appearance::default()).expect("the shipped tokens resolve");
        let t = &theme.tokens;
        Sizes {
            open: (t.size_chooser_width as f64, t.size_chooser_height as f64),
            save: (t.size_chooser_save as f64, SAVE_HEIGHT),
            min: (t.size_chooser_min_width as f64, t.size_chooser_min_height as f64),
        }
    })
}

#[derive(Clone)]
pub struct PanelWindow {
    pub shared: Rc<Shared>,
    pub ask: Ask,
}

/// Where the panel opens: the folder asked for, else the one this app last used, else Home.
fn start_folder(ask: &Ask, kept: &PanelMemory) -> PathBuf {
    [ask.current_folder.clone(), kept.folder.clone()]
        .into_iter()
        .flatten()
        .find(|p| p.is_dir())
        .or_else(places::home)
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// The folders from `folder` up to the root, as the folder pop-up lists them.
fn ancestors(folder: &std::path::Path) -> Vec<PathBuf> {
    folder.ancestors().map(PathBuf::from).collect()
}

/// The names SaveFiles or Save would replace in `folder`.
fn taken(folder: &std::path::Path, names: &[String]) -> Vec<String> {
    names.iter().filter(|n| folder.join(n).exists()).cloned().collect()
}

impl App for PanelWindow {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let t = &theme.tokens;
        let shared = self.shared.clone();
        let ask = Rc::new(self.ask.clone());
        let kept = use_hook({
            let (shared, app) = (shared.clone(), ask.app_id.clone());
            move || shared.panel_memory(&app)
        });
        let handle: TabHandle = use_hook({
            let (shared, ask, kept) = (shared.clone(), ask.clone(), kept.clone());
            move || {
                let mut first = crate::tab::Tab::new(shared.next_tab(), Place::Folder(start_folder(&ask, &kept)));
                first.folder.set_show_hidden(*shared.hidden.peek());
                let view = kept.view;
                let memory = shared.clone();
                let handle = TabHandle {
                    tab: State::create(first),
                    live: Live::new(Rc::new(move |place: &Place| {
                        let mut shown = memory.shown_for(place);
                        if let Some(view) = view {
                            shown.view = view;
                        }
                        shown
                    }), Some(current_scope_id())),
                    scroll: ScrollController::new(0., 0.),
                };
                tab::load(handle.tab, &handle.live, false);
                handle
            }
        });
        let mut tab = handle.tab;
        let mut places = use_state(Places::default);
        use_hook(move || {
            spawn(async move {
                if let Some(read) = off_thread(places::read).await {
                    places.set(read);
                }
            });
        });
        let query = use_state(String::new);
        let key = isle_app::this_window();
        let desktop = isle_app::Desktop::get();
        let mut going = use_state(|| None::<String>);
        let (find, name_id) = (use_a11y(), use_a11y());
        let mut filter_at = use_state(|| ask.current_filter.unwrap_or(0));
        let mut values = use_state({
            let ask = ask.clone();
            move || ask.choices.iter().map(|c| (c.id.clone(), c.initial.clone())).collect::<Vec<_>>()
        });
        let mut name = use_state({
            let ask = ask.clone();
            move || ask.current_name.clone().unwrap_or_else(|| "Untitled".into())
        });
        let expanded = use_state(|| kept.expanded);
        // The names a save would replace, and the paths it answers with once replaced.
        let mut replacing = use_state(|| None::<(Vec<String>, Vec<PathBuf>)>);
        let answered = use_hook(|| Rc::new(Cell::new(false)));
        let drop_target = use_state(|| None::<PathBuf>);
        let press = use_state(|| None::<(PathBuf, f64, f64)>);

        // Closed any other way, it answers cancel.
        use_drop({
            let (shared, answered, id) = (shared.clone(), answered.clone(), ask.id);
            move || {
                if !answered.replace(true) {
                    shared.answer_choose(id, Answer::cancelled());
                }
            }
        });
        // What is typed in search filters the folder shown.
        use_side_effect(move || {
            let typed = query.read().trim().to_lowercase();
            let want = (!typed.is_empty()).then_some(typed);
            if tab.peek().folder.filter() != want.as_deref() {
                let mut t = tab.write();
                t.folder.set_filter(want.as_deref());
                t.prune();
                t.rev += 1;
            }
        });

        let filter = ask.filters.get(*filter_at.read()).cloned();
        let folders_only = ask.directory || ask.kind == Kind::SaveFiles;
        let chooses = Choosable { filter: filter.clone().filter(|_| !folders_only), folders_only };
        let folder = tab.read().place.folder().map(PathBuf::from);

        // The browser's size, kept for the app as the panel is answered; collapsed Save's is not.
        let keep_size = {
            let (shared, app, platform, window) = (shared.clone(), ask.app_id.clone(), Platform::get(), Platform::window_id());
            let collapsed_save = ask.kind == Kind::Save;
            Rc::new(move || {
                if collapsed_save && !*expanded.peek() {
                    return;
                }
                let (shared, app) = (shared.clone(), app.clone());
                platform.with_window(window, move |w| {
                    let size = w.surface_size().to_logical::<f64>(w.scale_factor());
                    shared.keep_panel_size(&app, (size.width, size.height));
                });
            })
        };
        let finish = {
            let keep_size = keep_size.clone();
            let (shared, ask, answered) = (shared.clone(), ask.clone(), answered.clone());
            let filter = filter.clone();
            move |paths: Vec<PathBuf>| {
                if answered.replace(true) {
                    return;
                }
                let view = tab.peek().shown.view;
                let here = tab.peek().place.folder().map(PathBuf::from);
                let size = shared.panel_memory(&ask.app_id).size;
                shared.keep_panel(&ask.app_id, PanelMemory { folder: here, view: Some(view), expanded: *expanded.peek(), size });
                keep_size();
                if ask.kind != Kind::SaveFiles && !ask.directory {
                    let (files, app) = (paths.clone(), ask.app_id.clone());
                    std::thread::spawn(move || {
                        for path in files {
                            let mime = isle_apps::mimeapps::kind_of(&path);
                            if let Err(err) = isle_fs::recents::add(&path, &mime, &app, &app) {
                                tracing::warn!("not added to Recents: {err}");
                            }
                        }
                    });
                }
                let answer = Answer {
                    response: SUCCESS,
                    uris: paths.iter().map(|p| isle_fs::recents::uri(p)).collect(),
                    choices: values.peek().clone(),
                    filter: filter.clone(),
                };
                shared.answer_choose(ask.id, answer);
            }
        };
        let cancel = {
            let (shared, ask, answered, keep_size) = (shared.clone(), ask.clone(), answered.clone(), keep_size.clone());
            move || {
                keep_size();
                if !answered.replace(true) {
                    shared.answer_choose(ask.id, Answer::cancelled());
                }
            }
        };
        let accept = {
            let (ask, finish, chooses, live) = (ask.clone(), finish.clone(), chooses.clone(), handle.live.clone());
            move || {
                let mut replacing = replacing;
                let t = tab.peek();
                let Some(here) = t.place.folder().map(PathBuf::from) else { return };
                let picked: Vec<_> = t.selection.iter().filter_map(|p| t.entry(p).cloned()).collect();
                drop(t);
                match ask.kind {
                    Kind::Open => {
                        // A folder alone selected in a file request is gone into, as Finder does.
                        if let [one] = picked.as_slice()
                            && one.is_dir()
                            && !ask.directory
                        {
                            tab::go(tab, &live, Place::Folder(one.path.clone()), None);
                            return;
                        }
                        let mut paths: Vec<PathBuf> = picked.iter().filter(|e| chooses.allows(e)).map(|e| e.path.clone()).collect();
                        if paths.is_empty() && ask.directory {
                            paths.push(here);
                        }
                        if !ask.multiple {
                            paths.truncate(1);
                        }
                        if !paths.is_empty() {
                            finish(paths);
                        }
                    }
                    Kind::Save => {
                        let typed = name.peek().trim().to_owned();
                        if typed.is_empty() || typed.contains('/') {
                            return;
                        }
                        let path = here.join(&typed);
                        if path.exists() {
                            replacing.set(Some((vec![typed], vec![path])));
                        } else {
                            finish(vec![path]);
                        }
                    }
                    Kind::SaveFiles => {
                        let into = match picked.as_slice() {
                            [one] if one.is_dir() => one.path.clone(),
                            _ => here,
                        };
                        let paths: Vec<PathBuf> = ask.files.iter().map(|n| into.join(n)).collect();
                        let names = taken(&into, &ask.files);
                        if names.is_empty() {
                            finish(paths);
                        } else {
                            replacing.set(Some((names, paths)));
                        }
                    }
                }
            }
        };

        let on_pick = EventHandler::new({
            let (ask, finish, chooses, live) = (ask.clone(), finish.clone(), chooses.clone(), handle.live.clone());
            move |pick: Pick| match pick {
                Pick::Click(path, held) => {
                    let mut t = tab.write();
                    if ask.multiple && held.cmd {
                        t.toggle(path.clone());
                    } else if ask.multiple && held.shift {
                        t.extend_to(&path);
                    } else {
                        t.select_only(path.clone());
                    }
                    let entry = t.entry(&path).cloned();
                    drop(t);
                    // Choosing a file in Save takes its name.
                    if ask.kind == Kind::Save
                        && let Some(entry) = entry.filter(|e| !e.is_dir())
                    {
                        name.set(entry.name);
                    }
                }
                Pick::Open(path, _) => {
                    let entry = tab.peek().entry(&path).cloned();
                    let Some(entry) = entry else { return };
                    if entry.is_dir() {
                        tab::go(tab, &live, Place::Folder(path), None);
                    } else if ask.kind == Kind::Open && chooses.allows(&entry) {
                        finish(vec![path]);
                    }
                }
                Pick::Nothing => tab.write().deselect(),
                Pick::Menu(..) | Pick::Header(_) => {}
                Pick::Disclose(folder, all) => {
                    if tab.peek().expanded.contains(&folder) {
                        tab::collapse(tab, &live, &folder);
                    } else {
                        tab::expand(tab, &live, folder, all);
                    }
                }
                Pick::Shown(next) => {
                    let mut t = tab.write();
                    let order = isle_fs::Order { by: next.sort, reverse: next.reverse, ..t.folder.order() };
                    t.folder.set_order(order);
                    t.shown = next;
                    t.rev += 1;
                }
            }
        });

        let layout = use_state(crate::keys::Layout::default);
        let cursor_at = use_state(|| None::<(f32, f32)>);
        let view_menu = use_state(|| false);
        let bookmark_at = use_state(|| None::<usize>);
        let typed = use_state(crate::keys::Typed::default);
        let opening = ask.kind == Kind::Open;
        let on_key = {
            let (accept, cancel) = (accept.clone(), cancel.clone());
            let live_keys = handle.live.clone();
            let shared = shared.clone();
            move |e: Event<KeyboardEventData>| {
                if replacing.peek().is_some() || going.peek().is_some() || *view_menu.peek() {
                    return;
                }
                // The name field or the search field has the keys while focused.
                let typing = name_id.is_focused() || find.is_focused();
                let plain = !e.modifiers.intersects(Modifiers::META | Modifiers::CONTROL);
                match &e.key {
                    // Escape in search clears it and leaves a search's results; elsewhere cancels.
                    Key::Named(NamedKey::Escape) if find.is_focused() => {
                        let mut query = query;
                        query.set(String::new());
                        find.request_unfocus();
                        if matches!(tab.peek().place, Place::Search(_)) {
                            tab::back(tab, &live_keys);
                        }
                    }
                    Key::Named(NamedKey::Escape) => cancel(),
                    Key::Character(c) if c == "." && e.modifiers.contains(Modifiers::META) => cancel(),
                    Key::Named(NamedKey::Enter) if !find.is_focused() => accept(),
                    Key::Character(c) if plain && !typing && c == " " && !typed.peek().going(std::time::Instant::now()) => {
                        let selection = tab.peek().selection.clone();
                        shared.toggle_quick_look(selection, 0, crate::quicklook::Caller::Window(key));
                    }
                    Key::Character(c) if plain && !typing && (c == "/" || c == "~") => going.set(Some(c.clone())),
                    _ if !typing && (opening || *expanded.peek()) => {
                        crate::keys::act(tab, &e, *layout.peek(), typed);
                    }
                    _ => {}
                }
            }
        };

        let interact = Interact {
            rename: None,
            cut: Vec::new(),
            dragging: false,
            drop_target,
            press,
            chooses: Some(chooses.clone()),
            layout,
            ringed: Vec::new(),
            blink: false,
            writing: 0.,
            cursor_at,
            view_menu,
            release: None,
        };
        let focused = *Platform::get().current_window().is_app_focused.read();
        let rev = tab.read().rev;
        let saving_collapsed = ask.kind == Kind::Save && !*expanded.read();
        let accept_label = ask.accept_label.clone().unwrap_or_else(|| match ask.kind {
            Kind::Open if ask.directory => "Choose".into(),
            Kind::Open => "Open".into(),
            _ => "Save".into(),
        });
        let can_accept = match ask.kind {
            Kind::Open => {
                let t = tab.read();
                ask.directory || t.selection.iter().filter_map(|p| t.entry(p)).any(|e| e.is_dir() || chooses.allows(e))
            }
            Kind::Save => !name.read().trim().is_empty(),
            Kind::SaveFiles => true,
        };

        let resize = {
            let (shared, ask) = (shared.clone(), ask.clone());
            move |open: bool| {
                let b = bounds(&ask, !open, shared.panel_memory(&ask.app_id).size);
                Platform::get().with_window(Platform::window_id(), move |window| {
                    use freya::winit::dpi::LogicalSize;
                    window.set_max_surface_size(b.max.map(|(w, h)| LogicalSize::new(w, h).into()));
                    window.set_min_surface_size(Some(LogicalSize::new(b.min.0, b.min.1).into()));
                    let _ = window.request_surface_size(LogicalSize::new(b.size.0, b.size.1).into());
                });
            }
        };
        let toggle_expanded = move || {
            let mut expanded = expanded;
            let open = !*expanded.peek();
            expanded.set(open);
            resize(open);
        };

        // The foot: Show and the choices, then New Folder, Cancel and the default.
        let filters_row = (!ask.filters.is_empty() && !folders_only).then(|| {
            rect()
                .horizontal()
                .cross_align(Alignment::Center)
                .spacing(t.space_s)
                .child(text::line(&theme, text::Style::Body, colour(t.colour_text), if ask.kind == Kind::Save { "Format:" } else { "Show:" }))
                .child(PopUp::new(
                    ask.filters.iter().map(|f| f.name.clone()).collect(),
                    *filter_at.read(),
                    "Show",
                    {
                        let ask = ask.clone();
                        move |i: usize| {
                            filter_at.set(i);
                            if ask.kind == Kind::Save
                                && let Some(f) = ask.filters.get(i)
                            {
                                let next = crate::chooser::with_extension(&name.peek(), f);
                                name.set(next);
                            }
                        }
                    },
                ))
                .into_element()
        });
        let choice_rows = ask.choices.iter().map(|c| {
            let id = c.id.clone();
            let now = values.read().iter().find(|(i, _)| *i == c.id).map(|(_, v)| v.clone()).unwrap_or_default();
            if c.options.is_empty() {
                CheckRow::new(c.label.clone(), now == "true")
                    .on_toggle(move |on: bool| {
                        let mut list = values.write();
                        if let Some(v) = list.iter_mut().find(|(i, _)| *i == id) {
                            v.1 = on.to_string();
                        }
                    })
                    .into_element()
            } else {
                let options = c.options.clone();
                let at = options.iter().position(|(o, _)| *o == now).unwrap_or(0);
                rect()
                    .horizontal()
                    .cross_align(Alignment::Center)
                    .spacing(t.space_s)
                    .child(text::line(&theme, text::Style::Body, colour(t.colour_text), format!("{}:", c.label)))
                    .child(PopUp::new(options.iter().map(|(_, l)| l.clone()).collect(), at, c.label.clone(), move |i: usize| {
                        let mut list = values.write();
                        if let Some(v) = list.iter_mut().find(|(k, _)| *k == id) {
                            v.1 = options[i].0.clone();
                        }
                    }))
                    .into_element()
            }
        });
        let has_options = has_options(&ask);
        let options_row = rect()
            .width(Size::fill())
            .horizontal()
            .cross_align(Alignment::Center)
            .spacing(t.space_l)
            .maybe_child(filters_row)
            .children(choice_rows);
        let new_folder = move || {
            let mut tab = tab;
            let Some(into) = tab.peek().place.folder().map(PathBuf::from) else { return };
            let made = into.join(isle_fs::jobs::free_name(&into, "untitled folder", true));
            if std::fs::create_dir(&made).is_ok() {
                tab.write().reveal = Some(made);
            }
        };

        // The panel's menus and keys, carried out on its tab.
        {
            let t = tab.read();
            isle_app::use_commands(panel_commands(t.shown.view, !t.selection.is_empty(), t.folder.shows_hidden(), !t.back.is_empty(), !t.forward.is_empty()));
        }
        use_side_effect({
            let (shared, live, new_folder) = (shared.clone(), handle.live.clone(), new_folder.clone());
            move || {
                let chosen: Vec<String> = desktop.commands.read().clone();
                if chosen.is_empty() {
                    return;
                }
                let mut queue = desktop.commands;
                queue.write().clear();
                let (mut tab, at) = (tab, tab);
                let go = |place: Place| tab::go(at, &live, place, None);
                let fav = |label: &str| places.peek().favourites.iter().find(|r| r.label == label).map(|r| r.place.clone());
                for id in chosen {
                    match id.as_str() {
                        "new-folder" => new_folder(),
                        "quick-look" => {
                            let selection = tab.peek().selection.clone();
                            shared.toggle_quick_look(selection, 0, crate::quicklook::Caller::Window(key));
                        }
                        "find" => find.request_focus(),
                        "as-icons" | "as-list" | "as-columns" => {
                            let view = match id.as_str() {
                                "as-icons" => View::Icons,
                                "as-list" => View::List,
                                _ => View::Columns,
                            };
                            let mut t = tab.write();
                            t.shown.view = view;
                            t.rev += 1;
                        }
                        "toggle-hidden" => {
                            let mut t = tab.write();
                            let show = !t.folder.shows_hidden();
                            t.folder.set_show_hidden(show);
                            t.prune();
                            t.rev += 1;
                        }
                        "back" => tab::back(tab, &live),
                        "forward" => tab::forward(tab, &live),
                        "enclosing" => {
                            let up = tab.peek().place.folder().and_then(|f| f.parent().map(PathBuf::from));
                            if let Some(up) = up {
                                go(Place::Folder(up));
                            }
                        }
                        "go-recents" => go(Place::Recents),
                        "go-home" => {
                            if let Some(home) = places::home() {
                                go(Place::Folder(home));
                            }
                        }
                        "go-documents" | "go-desktop" | "go-downloads" => {
                            let label = match id.as_str() {
                                "go-documents" => "Documents",
                                "go-desktop" => "Desktop",
                                _ => "Downloads",
                            };
                            if let Some(place) = fav(label) {
                                go(place);
                            }
                        }
                        "go-to-folder" => going.set(Some(String::new())),
                        _ => {}
                    }
                }
            }
        });
        // A file dragged from Files onto the panel: its folder shown, the file selected.
        let drag = isle_app::use_drag();
        use_side_effect({
            let live = handle.live.clone();
            move || {
                if drag.dropped.read().is_empty() {
                    return;
                }
                let mut dropped = drag.dropped;
                let drops = std::mem::take(&mut *dropped.write());
                let first = drops.iter().find_map(|d| crate::transfer::read(crate::transfer::URIS, &d.data).0.into_iter().next());
                if let Some(path) = first
                    && let Some(folder) = path.parent()
                {
                    tab::go(tab, &live, Place::Folder(folder.to_owned()), Some(path.clone()));
                }
            }
        });
        let buttons = rect()
            .width(Size::fill())
            .horizontal()
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .spacing(t.space_s)
            .child(isle_ui::Button::new("New Folder").enabled(folder.is_some()).on_press(move |_| new_folder()).into_element())
            .child(rect().width(Size::flex(1.)))
            .child(isle_ui::Button::new("Cancel").on_press({
                let cancel = cancel.clone();
                move |_| cancel()
            }))
            .child(
                isle_ui::Button::new(accept_label)
                    .kind(isle_ui::button::Kind::Default)
                    .enabled(can_accept)
                    .on_press({
                        let accept = accept.clone();
                        move |_| accept()
                    }),
            );
        let save_field = |width: f32| {
            let accept = accept.clone();
            isle_ui::TextField::new(name, "Save As")
                .a11y_id(name_id)
                .editing_part(crate::interact::name_part(&name.peek(), false))
                .width(Size::px(width))
                .on_submit(move |_: String| accept())
                .into_element()
        };
        let label = |words: &str| {
            rect()
                .width(Size::px(t.size_chooser_label))
                .main_align(Alignment::End)
                .horizontal()
                .child(text::line(&theme, text::Style::Body, colour(t.colour_text), words.to_owned()))
                .into_element()
        };
        let expand_button = |up: bool| {
            rect()
                .width(Size::px(t.size_control))
                .height(Size::px(t.size_control))
                .center()
                .corner_radius(t.radius_control)
                .background(colour(t.colour_control))
                .a11y_role(AccessibilityRole::Button)
                .a11y_alt(if up { "Show less" } else { "Show the browser" })
                .on_press(move |_| toggle_expanded())
                .child(Glyph::new(if up { "caret-up" } else { "caret-down" }, 12., colour(t.colour_text)))
                .into_element()
        };

        let body: Element = if saving_collapsed {
            // Where: the folder shown, recent folders, then Favourites.
            let mut wheres: Vec<PathBuf> = folder.iter().cloned().collect();
            for p in places::recents(20).iter().filter_map(|p| p.parent().map(PathBuf::from)) {
                if !wheres.contains(&p) && wheres.len() < 6 {
                    wheres.push(p);
                }
            }
            for row in &places.read().favourites {
                if let Place::Folder(p) = &row.place
                    && !wheres.contains(p)
                {
                    wheres.push(p.clone());
                }
            }
            let names = wheres.iter().map(|p| places::folder_name(p)).collect();
            let live = handle.live.clone();
            rect()
                .expanded()
                .padding((t.space_l, t.space_xl))
                .spacing(t.space_s)
                .background(colour(t.colour_window))
                .child(rect().horizontal().cross_align(Alignment::Center).spacing(t.space_s).child(label("Save As:")).child(save_field(320.)))
                .child(
                    rect()
                        .horizontal()
                        .cross_align(Alignment::Center)
                        .spacing(t.space_s)
                        .child(label("Where:"))
                        .child(rect().width(Size::px(320.)).child(PopUp::new(names, 0, "Where", move |i: usize| {
                            if let Some(p) = wheres.get(i) {
                                tab::go(tab, &live, Place::Folder(p.clone()), None);
                            }
                        })))
                        .child(expand_button(false)),
                )
                .maybe_child(has_options.then(|| rect().height(Size::px(t.space_s))))
                .maybe_child(has_options.then_some(options_row))
                .child(rect().height(Size::px(t.space_l)))
                .child(buttons)
                .into_element()
        } else {
            let live = handle.live.clone();
            let shown = tab.read().shown;
            let set_view = move |view: View| {
                let mut tab = tab;
                let mut t = tab.write();
                t.shown.view = view;
                t.rev += 1;
            };
            let here = folder.clone().unwrap_or_default();
            let ups = ancestors(&here);
            let nav = rect()
                .width(Size::fill())
                .height(Size::px(t.size_row_large))
                .padding((0., t.space_m))
                .horizontal()
                .content(Content::flex())
                .cross_align(Alignment::Center)
                .spacing(t.space_s)
                .background(colour(t.colour_window))
                .border(
                    Border::new()
                        .fill(colour(t.colour_hairline))
                        .width(BorderWidth { top: 0., right: 0., bottom: 1., left: 0. })
                        .alignment(BorderAlignment::Inner),
                )
                .child(icon_button(&theme, "caret-left", "Back", !tab.read().back.is_empty(), false, {
                    let live = live.clone();
                    move || tab::back(tab, &live)
                }))
                .child(icon_button(&theme, "caret-right", "Forward", !tab.read().forward.is_empty(), false, {
                    let live = live.clone();
                    move || tab::forward(tab, &live)
                }))
                .child(icon_button(&theme, "squares-four", "as Icons", true, shown.view == View::Icons, move || set_view(View::Icons)))
                .child(icon_button(&theme, "list-bullets", "as List", true, shown.view == View::List, move || set_view(View::List)))
                .child(icon_button(&theme, "columns", "as Columns", true, shown.view == View::Columns, move || set_view(View::Columns)))
                .child(rect().width(Size::px(200.)).child(PopUp::new(
                    ups.iter().map(|p| places::folder_name(p)).collect(),
                    0,
                    "Folder",
                    {
                        let live = live.clone();
                        move |i: usize| {
                            if let Some(p) = ups.get(i) {
                                tab::go(tab, &live, Place::Folder(p.clone()), None);
                            }
                        }
                    },
                )))
                .child(rect().width(Size::flex(1.)))
                .child(
                    isle_ui::TextField::new(query, "Search")
                        .a11y_id(find)
                        .placeholder("Search")
                        .width(Size::px(t.size_toolbar_search))
                        .leading(Glyph::new("magnifying-glass", t.size_glyph_small, colour(t.colour_text_2)))
                        .on_submit({
                            let live = live.clone();
                            // Return searches everything under the folder.
                            move |text: String| {
                                let term = text.trim().to_owned();
                                let place = tab.peek().place.clone();
                                if term.is_empty() || place.folder().is_none() {
                                    return;
                                }
                                let search = crate::ops::search_from(&place, term, Vec::new());
                                tab::go(tab, &live, Place::Search(Box::new(search)), None);
                            }
                        }),
                );
            let sidebar = Sidebar {
                places: places.read().clone(),
                prefs: shared.prefs(),
                saved: Vec::new(),
                shown: tab.read().place.clone(),
                volumes: shared.locations.volumes.read().clone(),
                shares: shared.locations.shares.read().clone(),
                space: shared.locations.space.read().clone(),
                dragging: false,
                drop_target,
                on_go: EventHandler::new({
                    let live = live.clone();
                    move |place: Place| tab::go(tab, &live, place, None)
                }),
                on_volume: EventHandler::new({
                    let live = live.clone();
                    move |volume: isle_disks::Volume| {
                        if let Some(point) = volume.mount_point {
                            tab::go(tab, &live, Place::Folder(PathBuf::from(point)), None);
                        }
                    }
                }),
                on_eject: EventHandler::new(|_| {}),
                on_menu: EventHandler::new(|_| {}),
                on_unmount: EventHandler::new(|_| {}),
                mounting: shared.mounting.read().clone(),
                on_hide: None,
                bookmark_at,
                on_reorder: None,
                collapsed: shared.collapsed.read().clone(),
                on_heading: EventHandler::new({
                    let shared = shared.clone();
                    move |heading: String| shared.toggle_group(&heading)
                }),
                width: t.size_sidebar_min,
                on_resize: None,
                under_toolbar: false,
            };
            let body = content(&theme, &handle, rev, focused, on_pick, interact, false);
            let foot = rect()
                .width(Size::fill())
                .padding((t.space_m, t.space_l))
                .spacing(t.space_s)
                .background(colour(t.colour_window))
                .border(
                        Border::new()
                            .fill(colour(t.colour_hairline))
                            .width(BorderWidth { top: 1., right: 0., bottom: 0., left: 0. })
                            .alignment(BorderAlignment::Inner),
                )
                .child(options_row)
                .child(buttons);

            rect()
                .expanded()
                .content(Content::flex())
                .background(colour(t.colour_window))
                .maybe_child((ask.kind == Kind::Save).then(|| {
                    rect()
                        .width(Size::fill())
                        .height(Size::px(t.size_row_large))
                        .padding((0., t.space_m))
                        .horizontal()
                        .center()
                        .spacing(t.space_s)
                        .child(label("Save As:"))
                        .child(save_field(280.))
                        .child(expand_button(true))
                        .into_element()
                }))
                .child(nav)
                .child(
                    rect()
                        .width(Size::fill())
                        .height(Size::flex(1.))
                        .horizontal()
                        .content(Content::flex())
                        .child(sidebar)
                        .child(rect().width(Size::flex(1.)).height(Size::fill()).child(body)),
                )
                .child(foot)
                .into_element()
        };

        let replace = replacing.read().clone().map(|(names, paths)| {
            let finish = finish.clone();
            let place = folder.as_deref().map(places::folder_name).unwrap_or_default();
            let (title, message) = match names.as_slice() {
                [one] => (
                    format!("“{one}” already exists. Do you want to replace it?"),
                    format!("A file or folder with the same name already exists in the folder {place}. Replacing it will overwrite its current contents."),
                ),
                many => (
                    format!("{} items already exist. Do you want to replace them?", many.len()),
                    format!("Items with the same names already exist in the folder {place}. Replacing them will overwrite their current contents."),
                ),
            };
            // Collapsed Save has no toolbar band to hang the alert under.
            isle_ui::alert_under(
                if saving_collapsed { 0. } else { t.size_toolbar },
                &title,
                &message,
                Vec::new(),
                vec![
                    isle_ui::AlertButton::destructive("Replace", EventHandler::new(move |_| finish(paths.clone()))),
                    ("Cancel".to_owned(), EventHandler::new(move |_| replacing.set(None))).into(),
                ],
            )
        });

        let go_to = going.read().clone().map(|start| {
            let live = handle.live.clone();
            crate::go_to::GoToFolder {
                start,
                from: tab.peek().place.folder().map(PathBuf::from),
                recent: shared.recent_folders(),
                on_done: EventHandler::new(move |to: Option<PathBuf>| {
                    going.set(None);
                    let Some(to) = to else { return };
                    match (to.is_dir(), to.parent()) {
                        (true, _) => tab::go(tab, &live, Place::Folder(to), None),
                        (false, Some(folder)) => tab::go(tab, &live, Place::Folder(folder.to_owned()), Some(to.clone())),
                        (false, None) => {}
                    }
                }),
            }
            .into_element()
        });
        rect()
            .expanded()
            .background(colour(t.colour_window))
            .on_global_key_down(on_key)
            .child(body)
            .maybe_child(go_to)
            .maybe_child(replace)
    }
}

/// The panel's commands: the Go, View and File keys a Files window has that a panel needs.
fn panel_commands(view: View, has_selection: bool, hidden: bool, back: bool, forward: bool) -> Vec<Command> {
    vec![
        Command::new("new-folder", "New Folder", Menu::File, 0).chord(Chord::cmd('n').shift()),
        Command::new("quick-look", "Quick Look", Menu::File, 1).chord(Chord::cmd('y')).enabled(has_selection),
        Command::new("find", "Find", Menu::File, 2).chord(Chord::cmd('f')),
        Command::new("as-icons", "as Icons", Menu::View, 0).chord(Chord::cmd('1')).checked(view == View::Icons),
        Command::new("as-list", "as List", Menu::View, 0).chord(Chord::cmd('2')).checked(view == View::List),
        Command::new("as-columns", "as Columns", Menu::View, 0).chord(Chord::cmd('3')).checked(view == View::Columns),
        Command::new("toggle-hidden", if hidden { "Hide Hidden Files" } else { "Show Hidden Files" }, Menu::View, 1)
            .chord(Chord::cmd('.').shift()),
        Command::new("back", "Back", Menu::Go, 0).chord(Chord::cmd('[')).enabled(back),
        Command::new("forward", "Forward", Menu::Go, 0).chord(Chord::cmd(']')).enabled(forward),
        Command::new("enclosing", "Enclosing Folder", Menu::Go, 0).chord(Chord::cmd_key(ChordKey::Up)),
        Command::new("go-recents", "Recents", Menu::Go, 1).chord(Chord::cmd('f').shift()),
        Command::new("go-documents", "Documents", Menu::Go, 1).chord(Chord::cmd('o').shift()),
        Command::new("go-desktop", "Desktop", Menu::Go, 1).chord(Chord::cmd('d').shift()),
        Command::new("go-downloads", "Downloads", Menu::Go, 1).chord(Chord::cmd('l').option()),
        Command::new("go-home", "Home", Menu::Go, 1).chord(Chord::cmd('h').shift()),
        Command::new("go-to-folder", "Go to Folder…", Menu::Go, 2).chord(Chord::cmd('g').shift()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chooser::{Kind, ask_of};

    #[test]
    fn collapsed_save_only_widens_and_the_browser_keeps_its_minimum() {
        let save = ask_of(1, Kind::Save, "org.app", "", "Save", &Default::default());
        let collapsed = bounds(&save, true, Some((1400., 860.)));
        assert_eq!(collapsed, Bounds { size: (520., 153.), min: (520., 153.), max: Some((0., 153.)) });

        assert_eq!(bounds(&save, false, None), Bounds { size: (760., 480.), min: (600., 380.), max: None });
        assert_eq!(bounds(&save, false, Some((1000., 700.))).size, (1000., 700.));
        assert_eq!(bounds(&save, false, Some((300., 200.))).size, (600., 380.));
    }
}

//! Quick Look's window: the items it was handed, one at a time, with ‹ › and an index sheet;
//! Space, Escape or ⌘Y close it (`p1/structure/files.md` § Quick Look).

use std::{path::PathBuf, rc::Rc};

use freya::prelude::*;
use isle_app::{Chord, ToolbarExt, WindowKey};
use isle_ui::{colour, text, use_theme};

use crate::{Shared, look::Look, preview::Preview, toolbar::icon_button, window::off_thread};

/// Who opened Quick Look, and so whose selection it follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Caller {
    Window(WindowKey),
    /// Another app over `QuickLook1`.
    Bus,
}

/// What waits on the answer to saving Markup's changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leave {
    /// Markup turned off.
    Markup,
    /// Quick Look closed.
    Close,
    /// Files quit.
    Quit,
    /// Something else shown in the window.
    Next,
}

/// The open Quick Look: its window, its items and the one shown.
#[derive(Clone, Copy, PartialEq)]
pub struct Open {
    pub key: WindowKey,
    pub items: State<Vec<PathBuf>>,
    pub index: State<usize>,
    pub marking: State<bool>,
    pub trimming: State<bool>,
    /// A screenshot opened from its thumbnail, in Markup.
    pub shot: State<bool>,
    /// Markup has changes not yet saved.
    pub dirty: State<bool>,
    /// Asking whether to save them before this.
    pub leaving: State<Option<Leave>>,
    pub caller: Caller,
}

/// Something to show in the window that is open.
pub struct Next {
    pub items: Vec<PathBuf>,
    pub index: usize,
    pub markup: bool,
    pub trim: bool,
    pub shot: bool,
    pub caller: Caller,
}

impl Open {
    /// Asks about unsaved Markup before `then`; false while it asks.
    pub fn may_leave(mut self, then: Leave) -> bool {
        if !*self.dirty.peek() {
            return true;
        }
        self.leaving.set(Some(then));
        false
    }
}

#[derive(Clone)]
pub struct QuickLookWindow {
    pub shared: Rc<Shared>,
    pub items: State<Vec<PathBuf>>,
    pub index: State<usize>,
    /// Markup is on.
    pub marking: State<bool>,
    /// Trim is on.
    pub trimming: State<bool>,
    pub shot: State<bool>,
    pub dirty: State<bool>,
    pub leaving: State<Option<Leave>>,
}

impl App for QuickLookWindow {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let t = &theme.tokens;
        let shared = self.shared.clone();
        let (items, mut index, mut marking) = (self.items, self.index, self.marking);
        let (dirty, leaving, shot) = (self.dirty, self.leaving, self.shot);
        // Counts the files Markup wrote, so what shows is read again.
        let mut written = use_state(|| 0u64);
        let mut indexing = use_state(|| false);
        let count = items.read().len();
        let at = (*index.read()).min(count.saturating_sub(1));
        let path = items.read().get(at).cloned();
        let mut entry = use_state(|| None::<isle_fs::Entry>);
        let mut opener = use_state(|| None::<(String, String)>);
        let mut editable = use_state(|| false);
        // Video or audio, which Trim cuts: whether it has pictures.
        let mut media = use_state(|| None::<bool>);
        let mut trimming = self.trimming;

        use_side_effect_with_deps(&path, move |path| {
            let Some(path) = path.clone() else { return };
            spawn(async move {
                let read = path.clone();
                let found = off_thread(move || {
                    let entry = isle_fs::Entry::at(&read).ok();
                    if let Some(mime) = entry.as_ref().and_then(|e| e.mime.as_deref()) {
                        crate::icons::warm(mime, crate::icons::LARGE);
                    }
                    let (launches, _) = crate::open::decide(std::slice::from_ref(&read));
                    let index = isle_apps::Index::scan(&isle_apps::Index::data_dirs());
                    let app = launches.into_iter().next().map(|(id, _)| (index.name(&id), id));
                    let kind = isle_apps::mimeapps::kind_of(&read);
                    let editable = crate::markup::editable(&kind);
                    let media = (kind.starts_with("video/") || kind.starts_with("audio/")).then(|| kind.starts_with("video/"));
                    (entry, app, editable, media)
                })
                .await;
                if let Some((found, app, can_mark, kind)) = found {
                    entry.set(found);
                    opener.set(app);
                    editable.set(can_mark);
                    media.set(kind);
                }
            });
        });
        use_drop({
            let shared = shared.clone();
            move || shared.quick_look_closed()
        });
        use_side_effect({
            let shared = shared.clone();
            move || shared.quick_look_at(*index.read())
        });

        // Markup and Trim hold the item they work on.
        let busy = *marking.read() || *trimming.read();
        let step = move |by: isize| {
            let mut index = index;
            let n = items.peek().len();
            if n > 1 && !*marking.peek() && !*trimming.peek() {
                let next = (*index.peek() as isize + by).rem_euclid(n as isize) as usize;
                index.set(next);
            }
        };
        let close = {
            let shared = shared.clone();
            move || shared.close_quick_look()
        };
        // ⌘C: an image as a PNG, with Markup's edits drawn in, and as its file when unchanged;
        // anything else as its file. The selection is made at once, while the window has the
        // keyboard to make it with; what must be drawn or encoded follows.
        let copy = {
            let shared = shared.clone();
            let path = path.clone();
            move |edits: crate::markup::Edits| {
                let (Some(data), Some(path)) = (shared.app().data(), path.clone()) else { return };
                tracing::info!("copying the item shown");
                if !*editable.peek() && !*shot.peek() {
                    data.set_selection(crate::transfer::contents(&[path], false));
                    return;
                }
                let bytes = match std::fs::read(&path) {
                    Ok(bytes) => bytes,
                    Err(err) => return tracing::warn!("not copied: {err}"),
                };
                let file = edits.is_empty().then_some(path);
                if file.is_some() && bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                    data.set_selection(crate::transfer::image(bytes, file.as_deref()));
                    return;
                }
                let types = crate::transfer::image(Vec::new(), file.as_deref()).into_iter().map(|(t, _)| t).collect();
                data.set_selection_later(types, move || match crate::markup::png(&bytes, &edits) {
                    Ok(png) => Some(crate::transfer::image(png, file.as_deref())),
                    Err(err) => {
                        tracing::warn!("not copied: {err}");
                        None
                    }
                });
            }
        };
        let trash = {
            let shared = shared.clone();
            let path = path.clone();
            move || {
                let Some(path) = path.clone() else { return };
                let shared = shared.clone();
                spawn(async move {
                    match off_thread(move || isle_fs::trash::trash(&path).map(drop)).await {
                        Some(Ok(())) => shared.leave_quick_look(Leave::Close),
                        Some(Err(err)) => tracing::warn!("not moved to the Trash: {err}"),
                        None => {}
                    }
                });
            }
        };
        // Markup and Trim take the keyboard while on.
        let on_key = {
            let (close, copy) = (close.clone(), copy.clone());
            // Caps Lock makes the letter a capital, which `Chord` allows for.
            move |e: Event<KeyboardEventData>| match &e.key {
                _ if *marking.peek() || *trimming.peek() => {}
                _ if Chord::cmd('c').matches(&e.key, e.code, e.modifiers) => copy(Default::default()),
                Key::Named(NamedKey::Escape) => close(),
                Key::Character(c) if c == " " => close(),
                Key::Character(c) if c.eq_ignore_ascii_case("y") && e.modifiers.contains(Modifiers::META) => close(),
                Key::Named(NamedKey::ArrowLeft) | Key::Named(NamedKey::ArrowUp) => step(-1),
                Key::Named(NamedKey::ArrowRight) | Key::Named(NamedKey::ArrowDown) => step(1),
                Key::Named(NamedKey::Enter) if e.modifiers.contains(Modifiers::META) => indexing.toggle(),
                _ => {}
            }
        };

        let name = path.as_deref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let open_with = opener.read().clone().map(|(app_name, app)| {
            let (shared, path) = (shared.clone(), path.clone());
            isle_ui::Button::new(format!("Open with {app_name}"))
                .small()
                .on_press(move |_| {
                    let (Some(bus), Some(path)) = (shared.app().bus(), path.clone()) else { return };
                    spawn(crate::open::launch(bus, app.clone(), vec![isle_thumbnail::uri(&path)]));
                })
                .into_element()
        });
        let toolbar = rect()
            .width(Size::fill())
            .height(Size::px(t.size_toolbar))
            .padding((0., t.space_l, 0., t.space_xxxl + t.space_xl + t.space_l))
            .horizontal()
            .content(Content::flex())
            .cross_align(Alignment::Center)
            .spacing(t.space_xs)
            .background(colour(t.colour_window))
            .border(
                Border::new()
                    .fill(colour(t.colour_hairline))
                    .width(BorderWidth { top: 0., right: 0., bottom: 1., left: 0. })
                    .alignment(BorderAlignment::Inner),
            )
            .toolbar()
            .maybe_child((count > 1).then(|| icon_button(&theme, "caret-left", "Previous", !busy, false, move || step(-1))))
            .maybe_child((count > 1).then(|| icon_button(&theme, "caret-right", "Next", !busy, false, move || step(1))))
            .maybe_child((count > 1).then(|| {
                text::line(&theme, text::Style::Callout, colour(t.colour_text_2), format!("{} of {count}", at + 1)).into_element()
            }))
            .child(
                rect()
                    .width(Size::flex(1.))
                    .main_align(Alignment::Center)
                    .horizontal()
                    .child(text::line(&theme, text::Style::Headline, colour(t.colour_text), name)),
            )
            .maybe_child((count > 1).then(|| {
                icon_button(&theme, "squares-four", "Index Sheet", !busy, *indexing.read(), move || {
                    let mut indexing = indexing;
                    indexing.toggle()
                })
            }))
            .maybe_child((*editable.read() && !busy).then(|| {
                let path = path.clone();
                icon_button(&theme, "arrow-arc-left", "Rotate Left", true, false, move || {
                    let Some(path) = path.clone() else { return };
                    spawn(async move {
                        let turned = off_thread(move || {
                            let image = image::open(&path).map_err(std::io::Error::other)?;
                            crate::markup::replace(&path, &image.rotate270().to_rgba8())
                        })
                        .await;
                        match turned {
                            Some(Ok(())) => {
                                let n = *written.peek();
                                written.set(n + 1);
                            }
                            Some(Err(err)) => tracing::warn!("not rotated: {err}"),
                            None => {}
                        }
                    });
                })
            }))
            .maybe_child(shot.read().then(|| {
                let trash = trash.clone();
                icon_button(&theme, "trash", "Move to Trash", true, false, move || trash())
            }))
            .maybe_child((!*shot.read()).then(|| icon_button(&theme, "pencil-simple", "Markup", *editable.read(), *marking.read(), {
                let shared = shared.clone();
                move || {
                    let mut marking = marking;
                    let open = shared.quick_look_open();
                    if !*marking.peek() || open.is_none_or(|o| o.may_leave(Leave::Markup)) {
                        marking.toggle();
                    }
                }
            })))
            .maybe_child(media.read().is_some().then(|| {
                icon_button(&theme, "scissors", "Trim", true, *trimming.read(), move || {
                    let mut trimming = trimming;
                    trimming.toggle();
                })
            }))
            .child(rect().width(Size::px(t.space_l)))
            .maybe_child(open_with);

        let facts = rect()
            .expanded()
            .center()
            .child(Preview { items: entry.read().clone().into_iter().collect(), folder: None, width: 360., pane: false, action: None, on_resize: None })
            .into_element();
        let body = match path {
            Some(_) if *indexing.read() => IndexSheet {
                items: items.read().clone(),
                on_pick: EventHandler::new(move |i: usize| {
                    index.set(i);
                    indexing.set(false);
                }),
            }
            .into_element(),
            // A shot is a picture Markup edits, known before its kind is read.
            Some(path) if *marking.read() && (*editable.read() || *shot.read()) => rect().key((path.clone(), *written.read())).expanded().child(crate::markup_view::MarkupView {
                path,
                dirty,
                leaving,
                on_end: EventHandler::new(move |wrote: bool| {
                    marking.set(false);
                    if wrote {
                        let n = *written.peek();
                        written.set(n + 1);
                    }
                }),
                on_leave: EventHandler::new({
                    let shared = shared.clone();
                    move |then: Leave| shared.leave_quick_look(then)
                }),
                shot: *shot.read(),
                on_copy: EventHandler::new(copy),
                on_trash: shot.read().then(|| EventHandler::new(move |_| trash())),
            })
            .into_element(),
            Some(path) if *trimming.read() && media.read().is_some() => rect().key((path.clone(), *written.read())).expanded().child(crate::trim::TrimView {
                video: media.read().unwrap_or(false),
                path,
                on_end: EventHandler::new(move |wrote: bool| {
                    trimming.set(false);
                    if wrote {
                        let n = *written.peek();
                        written.set(n + 1);
                    }
                }),
            })
            .into_element(),
            Some(path) => rect().key(*written.read()).expanded().child(Look { path, facts }).into_element(),
            None => facts,
        };
        rect()
            .expanded()
            .content(Content::flex())
            .background(colour(t.colour_view))
            .on_global_key_down(on_key)
            .child(toolbar)
            .child(rect().width(Size::fill()).height(Size::flex(1.)).child(body))
    }
}

/// Every item as a thumbnail; a click shows it.
#[derive(PartialEq)]
struct IndexSheet {
    items: Vec<PathBuf>,
    on_pick: EventHandler<usize>,
}

impl Component for IndexSheet {
    fn render(&self) -> impl IntoElement {
        let theme = use_theme();
        let t = &theme.tokens;
        let dark = theme.appearance.mode == isle_tokens::Mode::Dark;
        let tiles = self.items.iter().enumerate().filter_map(|(i, path)| {
            let entry = isle_fs::Entry::at(path).ok()?;
            let pick = self.on_pick.clone();
            Some(
                rect()
                    .key(i)
                    .width(Size::px(180.))
                    .padding(t.space_s)
                    .spacing(t.space_xs)
                    .cross_align(Alignment::Center)
                    .corner_radius(t.radius_control)
                    .a11y_role(AccessibilityRole::Button)
                    .a11y_alt(entry.name.clone())
                    .on_press(move |_| pick.call(i))
                    .child(crate::thumbnail::Thumbnail { entry: entry.clone(), size: 160., dark, remote: false, icon: None })
                    .child(text::line(&theme, text::Style::Callout, colour(t.colour_text), entry.name.clone()))
                    .into_element(),
            )
        });
        isle_ui::scroll_area(&theme)
            .expanded()
            .child(rect().width(Size::fill()).padding(t.space_l).horizontal().content(Content::Wrap { wrap_spacing: Some(t.space_s) }).children(tiles))
    }
}

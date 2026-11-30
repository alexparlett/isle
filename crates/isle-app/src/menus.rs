//! A window's menus drawn by the compositor outside it (`isle_menu_v1`): context menus,
//! pop-up buttons and pull-downs, exported over DBusMenu at the window's own path
//! (`p20a-windows.md` choices 14 and 17).

use std::{
    cell::RefCell,
    collections::{HashMap, VecDeque},
    rc::Rc,
    time::Duration,
};

use freya::prelude::*;
use futures_util::StreamExt;
use isle_menus::export::{Entry, MenuBar, MenuItem};
use isle_ui::menu::{HostRequest, Hosted, Mark, MenuEntry, MenuEvent, MenuHost, Side};
use tracing::warn;

use crate::{Worker, wayland::Extras};

/// The menu shown now, by the show that opened it.
struct Live {
    show: u64,
    entries: Rc<Vec<MenuEntry>>,
    /// The owner's id of each exported item.
    ids: HashMap<i32, u64>,
    on_event: EventHandler<MenuEvent>,
    chosen: bool,
}

struct Shows {
    /// Exported ids are never reused, so a choice from a menu since replaced finds nothing.
    next_id: i32,
    next_show: u64,
    /// Shows not yet closed, oldest first: the compositor closes them in turn.
    open: VecDeque<u64>,
    live: Option<Live>,
}

struct Inner {
    extras: Rc<RefCell<Option<Extras>>>,
    bus: zbus::Connection,
    service: String,
    path: String,
    exported: MenuBar,
    worker: Worker,
    shows: RefCell<Shows>,
    /// Wakes the task that reads `closed` while a menu is open.
    pump: futures_channel::mpsc::UnboundedSender<()>,
}

/// A window's menus shown by the compositor.
#[derive(Clone)]
pub(crate) struct Host(Rc<Inner>);

impl Host {
    /// Serves the window's menus at `path` and starts the tasks that hear back; `None` where
    /// the compositor does not show menus or there is no session bus.
    pub fn start(
        extras: Rc<RefCell<Option<Extras>>>,
        bus: Option<zbus::Connection>,
        worker: Worker,
        path: String,
    ) -> Option<Self> {
        let bus = bus?;
        let closes = extras.borrow().as_ref().filter(|e| e.shows_menus())?.menu_closes()?;
        let service = bus.unique_name()?.to_string();
        let (chose, mut choices) = futures_channel::mpsc::unbounded::<i32>();
        let exported = MenuBar::new(
            Vec::new(),
            std::sync::Arc::new(move |id| {
                let _ = chose.unbounded_send(id);
            }),
        );
        worker.spawn({
            let (bus, exported, path) = (bus.clone(), exported.clone(), path.clone());
            async move {
                if let Err(err) = bus.object_server().at(path.as_str(), exported).await {
                    warn!("the window's menus could not be served: {err}");
                }
            }
        });
        let (pump, mut wakes) = futures_channel::mpsc::unbounded();
        let host = Host(Rc::new(Inner {
            extras,
            bus,
            service,
            path,
            exported,
            worker,
            shows: RefCell::new(Shows {
                next_id: 1,
                next_show: 1,
                open: VecDeque::new(),
                live: None,
            }),
            pump,
        }));
        spawn({
            let host = host.clone();
            async move {
                while let Some(id) = choices.next().await {
                    host.chosen(id);
                }
            }
        });
        // The app's queue is read only when dispatched, so it is polled while a menu is open.
        spawn({
            let host = host.clone();
            let mut closes = closes;
            async move {
                while wakes.next().await.is_some() {
                    while !host.0.shows.borrow().open.is_empty() {
                        if let Some(extras) = host.0.extras.borrow().as_ref() {
                            extras.dispatch();
                        }
                        while closes.try_recv().is_ok() {
                            host.closed();
                        }
                        freya::prelude::timer(Duration::from_millis(16)).await;
                    }
                }
            }
        });
        Some(host)
    }

    /// What isle-ui's menus are shown through.
    pub fn menu_host(&self) -> MenuHost {
        let host = self.clone();
        MenuHost(Rc::new(move |request| Box::new(host.show(request)) as Box<dyn Hosted>))
    }

    fn show(&self, request: HostRequest) -> Shown {
        let inner = &self.0;
        let show = {
            let mut shows = inner.shows.borrow_mut();
            let show = shows.next_show;
            shows.next_show += 1;
            let mut ids = HashMap::new();
            let entries = export(&request.entries, &mut shows.next_id, &mut ids);
            inner.exported.replace(entries);
            shows.open.push_back(show);
            shows.live = Some(Live {
                show,
                entries: request.entries,
                ids,
                on_event: request.on_event,
                chosen: false,
            });
            show
        };
        let side = match request.side {
            Side::Below => crate::wayland::Side::Below,
            Side::Trailing => crate::wayland::Side::Trailing,
        };
        let by = match request.first_selected {
            true => crate::wayland::OpenedBy::Keyboard,
            false => crate::wayland::OpenedBy::Pointer,
        };
        if let Some(extras) = inner.extras.borrow().as_ref() {
            extras.show_menu(&inner.service, &inner.path, request.rect, side, by);
        }
        let _ = inner.pump.unbounded_send(());
        Shown { host: self.clone(), show }
    }

    fn chosen(&self, id: i32) {
        let handler = {
            let mut shows = self.0.shows.borrow_mut();
            let Some(live) = shows.live.as_mut() else { return };
            let Some(&owner) = live.ids.get(&id) else { return };
            live.chosen = true;
            (live.on_event.clone(), owner)
        };
        handler.0.call(MenuEvent::Chosen(handler.1));
    }

    fn closed(&self) {
        let back = {
            let mut shows = self.0.shows.borrow_mut();
            let Some(show) = shows.open.pop_front() else { return };
            match shows.live.take_if(|live| live.show == show) {
                Some(live) if !live.chosen => Some(live.on_event),
                _ => None,
            }
        };
        if let Some(on_event) = back {
            on_event.call(MenuEvent::Back);
        }
    }
}

/// One show of a menu, closed when its owner lets it go.
struct Shown {
    host: Host,
    show: u64,
}

impl Hosted for Shown {
    fn update(&self, entries: Rc<Vec<MenuEntry>>, on_event: EventHandler<MenuEvent>) -> bool {
        let inner = &self.host.0;
        let revision = {
            let mut shows = inner.shows.borrow_mut();
            let Shows { next_id, live, .. } = &mut *shows;
            let Some(live) = live.as_mut().filter(|l| l.show == self.show) else { return false };
            live.on_event = on_event;
            if live.entries == entries {
                return true;
            }
            let mut ids = HashMap::new();
            let exported = export(&entries, next_id, &mut ids);
            live.entries = entries;
            live.ids = ids;
            inner.exported.replace(exported)
        };
        if let Some(revision) = revision {
            let (bus, path) = (inner.bus.clone(), inner.path.clone());
            inner.worker.spawn(async move {
                if let Err(err) = MenuBar::announce(&bus, &path, revision).await {
                    warn!("the menu's change could not be announced: {err}");
                }
            });
        }
        true
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        let inner = &self.host.0;
        let open = inner.shows.borrow_mut().live.take_if(|l| l.show == self.show).is_some();
        if open && let Some(extras) = inner.extras.borrow().as_ref() {
            extras.dismiss_menu();
        }
    }
}

/// `entries` as DBusMenu's, numbered from `next`, with each number's owner id in `ids`.
fn export(entries: &[MenuEntry], next: &mut i32, ids: &mut HashMap<i32, u64>) -> Vec<Entry> {
    entries
        .iter()
        .map(|entry| match entry {
            MenuEntry::Separator => Entry::Separator,
            MenuEntry::Section(label) => Entry::Section(label.clone()),
            MenuEntry::Item(item) => {
                let id = *next;
                *next += 1;
                ids.insert(id, item.id);
                let children = item.submenu.as_ref().map(|sub| export(sub, next, ids)).unwrap_or_default();
                Entry::Item(MenuItem {
                    enabled: item.enabled,
                    checked: (item.mark == Mark::Check).then_some(true),
                    mixed: item.mark == Mark::Mixed,
                    diamond: item.mark == Mark::Diamond,
                    shortcut: item.hint.as_ref().map(shortcut),
                    badge: item.badge.clone(),
                    children,
                    ..MenuItem::new(id, item.label.clone())
                })
            }
        })
        .collect()
}

/// A hint as DBusMenu's chord: modifier names, then the key.
fn shortcut(hint: &isle_ui::menu::Hint) -> Vec<String> {
    let word = |w: &str| -> String {
        match w {
            "Cmd" => "Super",
            "Option" => "Alt",
            "Ctrl" => "Control",
            "↩" => "Return",
            "⎋" => "Escape",
            "⌫" => "BackSpace",
            "⌦" => "Delete",
            "⇥" => "Tab",
            "←" => "Left",
            "→" => "Right",
            "↑" => "Up",
            "↓" => "Down",
            "Space" => "space",
            other => other,
        }
        .to_owned()
    };
    // A PC keyboard's hint is the whole chord in words.
    if hint.modifiers.is_empty() {
        return hint.key.split('+').map(word).collect();
    }
    let mut words: Vec<String> = hint
        .modifiers
        .chars()
        .filter_map(|c| match c {
            '⌘' => Some("Super"),
            '⌃' => Some("Control"),
            '⌥' => Some("Alt"),
            '⇧' => Some("Shift"),
            _ => None,
        })
        .map(str::to_owned)
        .collect();
    words.push(word(&hint.key));
    words
}

#[cfg(test)]
mod tests {
    use super::*;
    use isle_ui::menu::{Hint, MenuItem as Row};

    #[test]
    fn entries_are_exported_numbered_with_their_marks_and_owner_ids() {
        let entries = vec![
            MenuEntry::Item(Row::new(7, "Cut").hint(Some(Hint { modifiers: "⌘".into(), key: "X".into() }))),
            MenuEntry::Separator,
            MenuEntry::Section("Sort By".into()),
            MenuEntry::Item(Row::new(0, "Name").mark(Mark::Check)),
            MenuEntry::Item(Row::new(0, "Open With").submenu(vec![MenuEntry::Item(
                Row::new(3, "Text").mark(Mark::Mixed).badge(Some("2".into())),
            )])),
        ];
        let (mut next, mut ids) = (40, HashMap::new());
        let out = export(&entries, &mut next, &mut ids);
        let Entry::Item(cut) = &out[0] else { panic!() };
        assert_eq!((cut.id, cut.shortcut.clone()), (40, Some(vec!["Super".to_owned(), "X".to_owned()])));
        assert!(matches!(out[1], Entry::Separator));
        assert!(matches!(&out[2], Entry::Section(l) if l == "Sort By"));
        let Entry::Item(name) = &out[3] else { panic!() };
        assert_eq!(name.checked, Some(true));
        let Entry::Item(open) = &out[4] else { panic!() };
        let Entry::Item(text) = &open.children[0] else { panic!() };
        assert!(text.mixed && text.badge.as_deref() == Some("2"));
        assert_eq!(next, 44, "numbers are not reused by the next show");
        assert_eq!((ids[&40], ids[&43]), (7, 3));
    }

    #[test]
    fn a_pc_keyboard_s_hint_is_read_as_words() {
        let hint = Hint { modifiers: String::new(), key: "Ctrl+Shift+↩".into() };
        assert_eq!(shortcut(&hint), ["Control", "Shift", "Return"]);
    }
}

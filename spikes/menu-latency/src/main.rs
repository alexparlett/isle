//! A window that opens a menu on each press and closes it on the next: in the window
//! (`overlay`), in a new window each time (`fresh`), or in a window kept open (`kept`).

use std::rc::Rc;

use freya::{prelude::*, winit::window::WindowId};
use isle_tokens::{Appearance, Source};
use isle_ui::{ContextMenu, GlassShapes, Menu, MenuEntry, MenuEvent, MenuItem, ThemeContext};
use menu_latency::log;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Overlay,
    Fresh,
    Kept,
}

fn entries() -> Rc<Vec<MenuEntry>> {
    let labels = [
        "Open", "Open With", "Move to Trash", "Get Info", "Rename", "Compress", "Duplicate", "Make Alias",
        "Quick Look", "Copy", "Share", "Tags…",
    ];
    let mut v: Vec<MenuEntry> = labels.iter().enumerate().map(|(i, l)| MenuEntry::Item(MenuItem::new(i as u64, *l))).collect();
    v.insert(4, MenuEntry::Separator);
    v.insert(9, MenuEntry::Separator);
    Rc::new(v)
}

fn provide() {
    use_provide_context(|| ThemeContext(State::create(Rc::new(Source::shipped().theme(&Appearance::default()).unwrap()))));
    use_provide_context(GlassShapes::default);
}

fn main() {
    let mode = match std::env::args().nth(1).as_deref() {
        Some("fresh") => Mode::Fresh,
        Some("kept") => Mode::Kept,
        _ => Mode::Overlay,
    };
    let open = State::create_global(false);
    let mut config = LaunchConfig::new().with_window(
        WindowConfig::new(move || parent(mode, open)).with_title("spike-parent").with_size(900., 600.),
    );
    if mode == Mode::Kept {
        config = config.with_window(WindowConfig::new(move || kept(open)).with_title("spike-menu").with_size(260., 320.));
    }
    launch(config)
}

fn toggle(mut open: State<bool>, mode: Mode, mut window: State<Option<WindowId>>) {
    let now = !*open.read();
    log(if now { "app_press open" } else { "app_press close" });
    open.set(now);
    if mode != Mode::Fresh {
        return;
    }
    if now {
        spawn(async move {
            let id = Platform::get()
                .launch_window(
                    WindowConfig::new(move || fresh(open)).with_title("spike-menu").with_size(260., 320.),
                )
                .await;
            window.set(Some(id));
        });
    } else if let Some(id) = window.write().take() {
        Platform::get().close_window(id);
    }
}

fn parent(mode: Mode, open: State<bool>) -> impl IntoElement {
    provide();
    let window = use_state(|| None::<WindowId>);
    let mut at = use_state(|| (0f32, 0f32));
    rect()
        .expanded()
        .background((236, 236, 236))
        .on_mouse_down(move |e: Event<MouseEventData>| {
            let p = e.element_location;
            at.set((p.x as f32, p.y as f32));
            toggle(open, mode, window);
        })
        .child("Press anywhere: a menu opens; press again: it closes.")
        .maybe_child((mode == Mode::Overlay && *open.read()).then(|| {
            ContextMenu::new(entries(), *at.read(), move |_: MenuEvent| {
                toggle(open, mode, window);
            })
        }))
}

fn fresh(open: State<bool>) -> impl IntoElement {
    provide();
    log("app_menu_window_render");
    let _ = open;
    rect().expanded().child(Menu::new(entries(), |_: MenuEvent| {}))
}

fn kept(open: State<bool>) -> impl IntoElement {
    provide();
    let shown = *open.read();
    log(if shown { "app_kept_render open" } else { "app_kept_render closed" });
    rect().expanded().maybe_child(shown.then(|| Menu::new(entries(), |_: MenuEvent| {})))
}

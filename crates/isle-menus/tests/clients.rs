//! The clients against menus exported as apps export them, on a private bus.

use std::{
    process::Command,
    sync::{Arc, Mutex},
    time::Duration,
};

use isle_menus::{
    Activation, Node, Shortcut, Source, Toggle, dbusmenu,
    exporter::{ActionsExport, DBusMenuExport, GMenuExport},
    gmenu, registrar,
};

struct Bus {
    address: String,
    pid: i32,
}

impl Bus {
    fn start() -> Self {
        let out = Command::new("dbus-daemon")
            .args([
                "--session",
                "--fork",
                "--nopidfile",
                "--print-address=1",
                "--print-pid=1",
            ])
            .output()
            .expect("dbus-daemon");
        let text = String::from_utf8(out.stdout).unwrap();
        let mut lines = text.lines();
        Self {
            address: lines.next().unwrap().to_owned(),
            pid: lines.next().unwrap().trim().parse().unwrap(),
        }
    }

    async fn connect(&self) -> zbus::Connection {
        zbus::connection::Builder::address(self.address.as_str())
            .unwrap()
            .build()
            .await
            .unwrap()
    }
}

impl Drop for Bus {
    fn drop(&mut self) {
        unsafe { libc_kill(self.pid) };
    }
}

unsafe fn libc_kill(pid: i32) {
    let _ = Command::new("kill").arg(pid.to_string()).status();
}

fn recorder() -> (Arc<Mutex<Vec<String>>>, isle_menus::exporter::OnActivate) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let sink = seen.clone();
    (
        seen,
        Arc::new(move |label| sink.lock().unwrap().push(label)),
    )
}

fn labels(nodes: &[Node]) -> Vec<String> {
    nodes
        .iter()
        .map(|n| match n {
            Node::Item(i) => i.label.clone(),
            Node::Separator => "-".into(),
            Node::Section(s) => format!("[{s}]"),
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_dbusmenu_tree_reads_with_its_shortcuts_toggles_and_a_submenu_filled_on_asking() {
    let bus = Bus::start();
    let app = bus.connect().await;
    let (seen, on_activate) = recorder();
    app.object_server()
        .at("/MenuBar/1", DBusMenuExport::new(on_activate))
        .await
        .unwrap();
    let service = app.unique_name().unwrap().to_string();
    let isle = bus.connect().await;

    let tree = dbusmenu::fetch(&isle, &service, "/MenuBar/1")
        .await
        .unwrap();
    let titles: Vec<&str> = tree.menus.iter().map(|m| m.label.as_str()).collect();
    assert_eq!(titles, ["File", "Edit", "Go", "Help"]);
    assert_eq!(
        labels(tree.menus[3].children.as_ref().unwrap()),
        ["About Test"],
        "a top-level menu filled only on asking is filled as the tree is read"
    );
    let file = &tree.menus[0];
    assert_eq!(
        labels(file.children.as_ref().unwrap()),
        ["New", "Open Recent", "-", "Quit"]
    );
    let new = tree.find(&["File", "New"]).unwrap();
    assert_eq!(
        new.shortcut,
        Some(Shortcut::Keys(vec![vec!["Control".into(), "n".into()]]))
    );
    assert!(!tree.find(&["Edit", "Paste"]).unwrap().enabled);
    assert_eq!(
        tree.find(&["Edit", "Word Wrap"]).unwrap().toggle,
        Toggle::Check(Some(true))
    );
    assert_eq!(
        tree.find(&["Edit", "Dark"]).unwrap().toggle,
        Toggle::Radio(false)
    );

    let recent = tree.find(&["File", "Open Recent"]).unwrap();
    assert!(recent.children.as_ref().unwrap().is_empty());
    let Some(Activation::DBusMenu { id }) = recent.fill else {
        panic!("a submenu to fill");
    };
    let filled = dbusmenu::fetch_submenu(&isle, &service, "/MenuBar/1", id)
        .await
        .unwrap();
    assert_eq!(labels(&filled), ["Recent One"]);

    let Activation::DBusMenu { id } = new.activation else {
        panic!()
    };
    dbusmenu::activate(&isle, &service, "/MenuBar/1", id)
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(*seen.lock().unwrap(), ["New"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_gmenu_model_reads_with_its_sections_and_actions_by_prefix() {
    let bus = Bus::start();
    let app = bus.connect().await;
    let (seen, on_activate) = recorder();
    app.object_server()
        .at("/org/test/menus/menubar", GMenuExport::new())
        .await
        .unwrap();
    app.object_server()
        .at("/org/test", ActionsExport::app(on_activate.clone()))
        .await
        .unwrap();
    app.object_server()
        .at("/org/test/window/1", ActionsExport::window(on_activate))
        .await
        .unwrap();
    let source = Source::GMenu {
        service: app.unique_name().unwrap().to_string(),
        menubar: "/org/test/menus/menubar".into(),
        application: Some("/org/test".into()),
        window: Some("/org/test/window/1".into()),
        unity: None,
    };
    let isle = bus.connect().await;
    let tree = gmenu::fetch(&isle, &source).await.unwrap();
    let titles: Vec<&str> = tree.menus.iter().map(|m| m.label.as_str()).collect();
    assert_eq!(titles, ["File", "Edit"]);
    assert_eq!(
        labels(tree.menus[1].children.as_ref().unwrap()),
        ["Copy", "[View]", "Word Wrap"]
    );
    let copy = tree.find(&["Edit", "Copy"]).unwrap();
    assert_eq!(copy.shortcut, Some(Shortcut::Accel("<Primary>c".into())));
    assert_eq!(
        tree.find(&["Edit", "Word Wrap"]).unwrap().toggle,
        Toggle::Check(Some(true))
    );

    let Activation::GAction { path, name, target } = &copy.activation else {
        panic!()
    };
    assert_eq!(
        (path.as_str(), name.as_str()),
        ("/org/test/window/1", "copy")
    );
    let Source::GMenu { service, .. } = &source else {
        panic!()
    };
    gmenu::activate(&isle, service, path, name, target.as_ref())
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(*seen.lock().unwrap(), ["copy"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_registrar_records_windows_drops_a_sender_that_leaves_and_keeps_its_name() {
    let bus = Bus::start();
    let isle = bus.connect().await;
    let registrations = registrar::own(&isle).await.unwrap().unwrap();

    let app = bus.connect().await;
    let sender = app.unique_name().unwrap().to_string();
    app.call_method(
        Some(registrar::NAME),
        registrar::PATH,
        Some(registrar::NAME),
        "RegisterWindow",
        &(42u32, zvariant::ObjectPath::try_from("/MenuBar/1").unwrap()),
    )
    .await
    .unwrap();
    let found = registrations.for_window(42).unwrap();
    assert_eq!(
        (found.sender.as_str(), found.path.as_str()),
        (sender.as_str(), "/MenuBar/1")
    );
    assert_eq!(
        registrar::pid_of(&isle, &sender).await,
        Some(std::process::id())
    );

    drop(app);
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    while registrations.for_window(42).is_some() {
        assert!(
            std::time::Instant::now() < deadline,
            "the registration outlived its sender"
        );
        tokio::time::sleep(Duration::from_millis(30)).await;
    }

    // A second registrar finds the name taken and says by whom.
    let other = bus.connect().await;
    match registrar::own(&other).await.unwrap() {
        Err(registrar::Taken(owner)) => assert_eq!(owner, isle.unique_name().unwrap().to_string()),
        Ok(_) => panic!("the name changed hands"),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn an_apps_menu_bar_reads_back_and_its_updates_are_heard() {
    use isle_menus::export::{Entry, MenuBar, MenuItem};

    let bus = Bus::start();
    let app = bus.connect().await;
    let chosen = Arc::new(Mutex::new(Vec::new()));
    let sink = chosen.clone();
    let quit = MenuItem {
        shortcut: Some(vec!["Super".into(), "q".into()]),
        ..MenuItem::new(11, "Quit System Settings")
    };
    let changed = MenuItem {
        checked: Some(false),
        ..MenuItem::new(21, "Show Changed Settings")
    };
    let top = |changed: MenuItem| {
        vec![
            MenuItem {
                children: vec![
                    Entry::Item(MenuItem::new(10, "About System Settings")),
                    Entry::Separator,
                    Entry::Item(quit.clone()),
                ],
                ..MenuItem::new(1, "System Settings")
            },
            MenuItem {
                children: vec![Entry::Item(changed)],
                ..MenuItem::new(2, "View")
            },
        ]
    };
    let menubar = MenuBar::new(top(changed.clone()), Arc::new(move |id| sink.lock().unwrap().push(id)));
    app.object_server().at("/MenuBar/1", menubar.clone()).await.unwrap();
    let service = app.unique_name().unwrap().to_string();
    let isle = bus.connect().await;

    let tree = dbusmenu::fetch(&isle, &service, "/MenuBar/1").await.unwrap();
    assert_eq!(
        labels(tree.menus[0].children.as_ref().unwrap()),
        ["About System Settings", "-", "Quit System Settings"]
    );
    let item = tree.find(&["System Settings", "Quit System Settings"]).unwrap();
    assert_eq!(
        item.shortcut,
        Some(Shortcut::Keys(vec![vec!["Super".into(), "q".into()]]))
    );
    assert_eq!(tree.find(&["View", "Show Changed Settings"]).unwrap().toggle, Toggle::Check(Some(false)));

    let mut updates = dbusmenu::changes(&isle, &service, "/MenuBar/1").await.unwrap();
    menubar
        .update(&app, "/MenuBar/1", top(MenuItem { checked: Some(true), ..changed }))
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(2), futures_util::StreamExt::next(&mut updates))
        .await
        .expect("a layout update");
    let tree = dbusmenu::fetch(&isle, &service, "/MenuBar/1").await.unwrap();
    assert_eq!(tree.find(&["View", "Show Changed Settings"]).unwrap().toggle, Toggle::Check(Some(true)));

    let Activation::DBusMenu { id } = item.activation else { panic!() };
    dbusmenu::activate(&isle, &service, "/MenuBar/1", id).await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(*chosen.lock().unwrap(), vec![11]);
}

#[tokio::test(flavor = "multi_thread")]
async fn roles_badges_marks_and_sections_read_back_from_an_app_s_menus() {
    use isle_menus::export::{Entry, MenuBar, MenuItem};

    let bus = Bus::start();
    let app = bus.connect().await;
    let top = vec![
        MenuItem {
            children: vec![
                Entry::Item(MenuItem::new(10, "About Files").role("about")),
                Entry::Section("Recent".into()),
                Entry::Item(MenuItem {
                    badge: Some("3".into()),
                    ..MenuItem::new(11, "Updates")
                }),
                Entry::Item(MenuItem {
                    diamond: true,
                    ..MenuItem::new(12, "Notes")
                }),
            ],
            ..MenuItem::new(1, "Files").role("app")
        },
    ];
    let menubar = MenuBar::new(top, Arc::new(|_| {}));
    app.object_server().at("/MenuBar/1", menubar).await.unwrap();
    let service = app.unique_name().unwrap().to_string();
    let isle = bus.connect().await;

    let tree = dbusmenu::fetch(&isle, &service, "/MenuBar/1").await.unwrap();
    assert_eq!(tree.menus[0].role.as_deref(), Some("app"));
    let items = tree.menus[0].children.as_ref().unwrap();
    assert!(matches!(&items[1], Node::Section(label) if label == "Recent"));
    assert_eq!(tree.find(&["Files", "About Files"]).unwrap().role.as_deref(), Some("about"));
    assert_eq!(tree.find(&["Files", "Updates"]).unwrap().badge.as_deref(), Some("3"));
    assert!(tree.find(&["Files", "Notes"]).unwrap().diamond);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_empty_menu_an_app_exports_reads_back_with_its_role() {
    use isle_menus::export::{MenuBar, MenuItem};

    let bus = Bus::start();
    let app = bus.connect().await;
    let menubar = MenuBar::new(vec![MenuItem::new(1, "Help").role("help")], Arc::new(|_| {}));
    app.object_server().at("/MenuBar/1", menubar).await.unwrap();
    let service = app.unique_name().unwrap().to_string();
    let isle = bus.connect().await;
    let tree = dbusmenu::fetch(&isle, &service, "/MenuBar/1").await.unwrap();
    assert_eq!(tree.menus.len(), 1);
    assert_eq!(tree.menus[0].role.as_deref(), Some("help"));
}

#[tokio::test(flavor = "multi_thread")]
async fn an_apps_labels_read_back_with_their_underscores() {
    use isle_menus::export::{Entry, MenuBar, MenuItem};

    let bus = Bus::start();
    let app = bus.connect().await;
    let top = vec![MenuItem {
        children: vec![
            Entry::Section("snake_case".into()),
            Entry::Item(MenuItem::new(10, "Compress “Cairn-1.1-x86_64.AppImage”")),
        ],
        ..MenuItem::new(1, "_Files_")
    }];
    let menubar = MenuBar::new(top, Arc::new(|_| {}));
    app.object_server().at("/MenuBar/1", menubar).await.unwrap();
    let service = app.unique_name().unwrap().to_string();
    let isle = bus.connect().await;

    let tree = dbusmenu::fetch(&isle, &service, "/MenuBar/1").await.unwrap();
    assert_eq!(tree.menus[0].label, "_Files_");
    assert_eq!(
        labels(tree.menus[0].children.as_ref().unwrap()),
        ["[snake_case]", "Compress “Cairn-1.1-x86_64.AppImage”"]
    );
}

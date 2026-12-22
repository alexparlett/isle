//! The panes headless, against the defaults and state a test gives them.

use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

use freya::prelude::*;
use freya_testing::{
    TestingRunner,
    prelude::{MouseEventName, PlatformEvent},
};
use isle_app::{Desktop, Request, Write};
use isle_bus::Snapshot;
use isle_settings::Value;

use crate::{
    frame::{Frame, MemoryDir},
    services::{Act, Services},
};

type Setup = Rc<RefCell<Option<Box<dyn Fn(Desktop, Services)>>>>;

/// What a test reads back: the desktop and the services the window was given.
#[derive(Default, Clone)]
struct Handles(Rc<RefCell<Option<(Desktop, Services)>>>);

impl Handles {
    fn writes(&self) -> Vec<Write> {
        self.0.borrow().as_ref().unwrap().0.writes.peek().clone()
    }

    fn acts(&self) -> Vec<Act> {
        self.0.borrow().as_ref().unwrap().1.acts.peek().clone()
    }

    fn services(&self) -> Services {
        self.0.borrow().as_ref().unwrap().1
    }
}

fn defaults() -> BTreeMap<String, Value> {
    let mut all = BTreeMap::new();
    isle_settings::Section::flatten(&isle_settings::schema::Settings::default(), "", &mut all);
    all
}

fn settle(test: &mut TestingRunner) {
    for _ in 0..8 {
        test.sync_and_update();
    }
}

fn labels(test: &TestingRunner) -> Vec<String> {
    test.find_many(|_, element| Label::try_downcast(element).map(|l| l.text.to_string()))
}

fn shows(test: &TestingRunner, text: &str) -> bool {
    labels(test).iter().any(|l| l == text)
}

fn click(test: &mut TestingRunner, caption: &str) {
    let at = test
        .find(|node, element| {
            Label::try_downcast(element)
                .filter(|label| label.text == caption)
                .map(|_| node.layout().area.center())
        })
        .unwrap_or_else(|| panic!("nothing reads {caption:?}: {:?}", labels(test)));
    test.click_cursor((f64::from(at.x), f64::from(at.y)));
    settle(test);
}

/// The last label reading `caption`: a menu's item over a row of the same name.
fn click_last(test: &mut TestingRunner, caption: &str) {
    let at = test
        .find_many(|node, element| {
            Label::try_downcast(element)
                .filter(|label| label.text == caption)
                .map(|_| node.layout().area.center())
        })
        .pop()
        .unwrap_or_else(|| panic!("nothing reads {caption:?}: {:?}", labels(test)));
    test.click_cursor((f64::from(at.x), f64::from(at.y)));
    settle(test);
}

/// The control at the trailing end of the row labelled `caption`: its switch or pop-up.
fn click_control(test: &mut TestingRunner, caption: &str) {
    let row = test
        .find(|node, element| {
            Label::try_downcast(element)
                .filter(|label| label.text == caption)
                .map(|_| node.layout().area)
        })
        .unwrap_or_else(|| panic!("no row {caption:?}: {:?}", labels(test)));
    // The form's right edge, inside the row's padding, on the label's line.
    let x = (900. - 220.) / 2. + 220. + 600. / 2. - 30.;
    test.click_cursor((x as f64, f64::from(row.center().y)));
    settle(test);
}

/// Clicks the control of the row labelled `caption` whose description starts `described`:
/// a described row centres its control on the label and description together.
fn click_described(test: &mut TestingRunner, caption: &str, described: &str) {
    let area = |test: &TestingRunner, wanted: &dyn Fn(&str) -> bool| {
        test.find(|node, element| {
            Label::try_downcast(element)
                .filter(|label| wanted(&label.text))
                .map(|_| node.layout().area)
        })
        .unwrap_or_else(|| panic!("no label for {caption:?}: {:?}", labels(test)))
    };
    let top = area(test, &|t| t == caption).min_y();
    let bottom = area(test, &|t| t.starts_with(described)).max_y();
    let x = (900. - 220.) / 2. + 220. + 600. / 2. - 30.;
    test.click_cursor((x as f64, f64::from((top + bottom) / 2.)));
    settle(test);
}

/// Settings opened at `uri` with the defaults, after `setup` gives its state.
fn open(uri: &str, setup: impl Fn(Desktop, Services) + 'static) -> (TestingRunner, Handles) {
    let dir = std::env::temp_dir().join(format!(
        "isle-settings-panes-{}-{}",
        uri.replace(['/', ':'], "-"),
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let handles = Handles::default();
    let setup: Setup = Rc::new(RefCell::new(Some(Box::new(setup))));
    let (uri, kept) = (uri.to_owned(), handles.clone());
    let (mut test, _) = TestingRunner::new(
        move || {
            use_provide_context(|| MemoryDir(dir.clone()));
            let services = use_provide_context(Services::still);
            let desktop = isle_app::provide_for_tests(defaults());
            if let Some(act) = setup.borrow_mut().take() {
                act(desktop, services);
                let mut requests = desktop.requests;
                requests.write().push(Request::Open {
                    uris: vec![uri.clone()],
                    token: None,
                });
                *kept.0.borrow_mut() = Some((desktop, services));
            }
            rect().expanded().child(Frame)
        },
        (900., 2400.).into(),
        |_| {},
        1.,
    );
    settle(&mut test);
    (test, handles)
}

#[test]
fn every_pane_opens_on_its_header_with_the_defaults() {
    for pane in crate::panes::PANES.iter() {
        let (test, _) = open(&format!("isle-settings://{}", pane.id), |_, _| {});
        assert!(
            shows(&test, pane.subtitle),
            "{}: {:?}",
            pane.id,
            labels(&test)
        );
    }
}

#[test]
fn a_switch_writes_its_key_and_slow_keys_brings_its_delay() {
    let (mut test, handles) = open("isle-settings://accessibility", |_, _| {});
    assert!(!shows(&test, "Acceptance delay"));
    click_control(&mut test, "Slow Keys");
    assert!(
        handles
            .writes()
            .contains(&Write::Set("keyboard.slow-keys".into(), Value::Int(500)))
    );
    assert!(shows(&test, "Acceptance delay"), "{:?}", labels(&test));
    click_control(&mut test, "Reduce motion");
    assert!(handles.writes().contains(&Write::Set(
        "appearance.reduce-motion".into(),
        Value::Bool(true)
    )));
}

#[test]
fn a_spotlight_source_turned_off_is_listed() {
    let (mut test, handles) = open("isle-settings://spotlight", |_, _| {});
    click_control(&mut test, "Menu items");
    assert!(
        handles.writes().contains(&Write::Set(
            "spotlight.sources-off".into(),
            Value::List(vec!["menu-items".into()])
        )),
        "{:?}",
        handles.writes()
    );
}

#[test]
fn advanced_shows_the_tokens_file_and_opens_it_in_the_editor() {
    let status = |ok: bool| isle_ipc::SettingsStatus {
        ok,
        file: "/home/a/.config/isle/tokens.kdl".into(),
        line: if ok { 0 } else { 3 },
        column: 0,
        message: if ok { String::new() } else { "unknown node `spce`".into() },
    };
    let (mut test, handles) = open("isle-settings://appearance", move |desktop, _| {
        let (mut st, mut text) = (desktop.tokens_status, desktop.tokens_text);
        st.set(Some(status(true)));
        text.set(String::new());
    });
    click(&mut test, "Advanced…");
    assert!(shows(&test, "The shipped tokens are in use."), "{:?}", labels(&test));
    click(&mut test, "Create in Editor…");
    assert!(handles.acts().contains(&Act::EditTokens {
        path: "/home/a/.config/isle/tokens.kdl".into(),
        shipped: false,
    }));
    click(&mut test, "Show Shipped Tokens");
    assert!(handles.acts().contains(&Act::EditTokens {
        path: String::new(),
        shipped: true,
    }));

    let (mut test, _) = open("isle-settings://appearance", move |desktop, _| {
        let (mut st, mut text) = (desktop.tokens_status, desktop.tokens_text);
        st.set(Some(status(true)));
        text.set("space { m 16 }\ncolour { dark { text \"#ffffff\" }; light { text \"#000000\" } }\n".into());
    });
    click(&mut test, "Advanced…");
    assert!(shows(&test, "Changes 2 tokens."), "{:?}", labels(&test));

    let (mut test, _) = open("isle-settings://appearance", move |desktop, _| {
        let mut st = desktop.tokens_status;
        st.set(Some(status(false)));
    });
    click(&mut test, "Advanced…");
    assert!(shows(&test, "Not loaded"), "{:?}", labels(&test));
}

fn wifi_state() -> isle_network::State {
    use isle_network::{Known, Link, Network, Wifi};
    let network = |ssid: &str, strength| Network {
        path: format!("/ap/{ssid}"),
        ssid: ssid.into(),
        strength,
        secured: true,
        known: None,
    };
    isle_network::State {
        wifi_enabled: true,
        wired: None,
        wifi: Some(Wifi {
            path: "/dev/wlan0".into(),
            link: Link::Connected,
            current: Some(network("Home", 80)),
            networks: vec![network("Office", 60), network("Café", 40)],
        }),
        vpns: Vec::new(),
        known: vec![
            Known {
                path: "/saved/home".into(),
                paths: vec!["/saved/home".into()],
                ssid: "Home".into(),
                auto_join: true,
            },
            Known {
                path: "/saved/office".into(),
                paths: vec!["/saved/office".into(), "/saved/office-2".into()],
                ssid: "Office".into(),
                auto_join: true,
            },
        ],
        wake: Default::default(),
        kill_switch: None,
    }
}

#[test]
fn wifi_lists_known_and_nearby_networks_and_joins_one() {
    let (mut test, handles) = open("isle-settings://wi-fi", |_, services| {
        let mut network = services.network;
        network.set(Snapshot {
            available: true,
            state: wifi_state(),
        });
    });
    assert!(shows(&test, "Known networks"));
    assert!(shows(&test, "Café"));
    // Home is the joined row alone; Office, known and in range, is listed once, under Known.
    let count = |name: &str| labels(&test).iter().filter(|l| *l == name).count();
    assert_eq!((count("Home"), count("Office")), (1, 1), "{:?}", labels(&test));
    assert!(
        handles.acts().contains(&Act::Scan("/dev/wlan0".into())),
        "{:?}",
        handles.acts()
    );
    click(&mut test, "Connect");
    assert!(
        handles.acts().iter().any(|a| matches!(a, Act::Join { device, network }
            if device == "/dev/wlan0" && network.ssid == "Office"
                && network.known.as_deref() == Some("/saved/office"))),
        "{:?}",
        handles.acts()
    );
}

#[test]
fn a_missing_adapter_is_the_panes_state() {
    let (test, _) = open("isle-settings://bluetooth", |_, services| {
        let mut bluetooth = services.bluetooth;
        bluetooth.set(Snapshot {
            available: true,
            state: Default::default(),
        });
    });
    assert!(shows(&test, "No Bluetooth adapter is connected."));
    let (test, _) = open("isle-settings://wi-fi", |_, _| {});
    assert!(shows(&test, "No Wi-Fi device is connected."));
}

fn display() -> isle_ipc::DisplayInfo {
    isle_ipc::DisplayInfo {
        name: "DP-1".into(),
        make: "Dell".into(),
        model: "U2723".into(),
        serial: "1".into(),
        width: 2560,
        height: 1440,
        refresh: 143912,
        scale: 1.,
        x: 0,
        y: 0,
        vrr_capability: "on-demand".into(),
        vrr_setting: "off".into(),
        vrr_on: false,
        enabled: true,
        transform: "normal".into(),
        modes: [
            (2560, 1440, 143912),
            (2560, 1440, 59951),
            (1920, 1080, 60000),
        ]
        .iter()
        .map(|(w, h, r)| isle_ipc::DisplayMode {
            width: *w,
            height: *h,
            refresh: *r,
        })
        .collect(),
        width_mm: 597,
        height_mm: 336,
        min_hz: 48,
        max_hz: 144,
        brightness: -1.,
        hdr_peak: 0.,
        hdr: false,
        sdr_white: 203.,
        bit_depth: 0,
    }
}

#[test]
fn displays_shows_the_selected_screens_rows_and_asks_to_keep_a_change() {
    let (mut test, handles) = open("isle-settings://displays", |_, services| {
        let mut displays = services.displays;
        displays.set(Snapshot {
            available: true,
            state: vec![display()],
        });
    });
    assert!(shows(&test, "2560 × 1440 (default)"), "{:?}", labels(&test));
    assert!(shows(&test, "144 Hz"));
    assert!(shows(&test, "This display supports 48–144 Hz."));
    assert!(shows(&test, "Brightness can't be set on this display."));

    click(&mut test, "144 Hz");
    click(&mut test, "60 Hz");
    let configured = handles.acts().into_iter().find_map(|a| match a {
        Act::Configure(json) => Some(json),
        _ => None,
    });
    assert_eq!(
        configured.as_deref(),
        Some(r#"{"Dell U2723 1":{"mode":"2560x1440@59.951"}}"#)
    );

    let mut change = handles.services().display_change;
    change.set(Some(7));
    settle(&mut test);
    assert!(
        shows(&test, "Do you want to keep these display settings?"),
        "{:?}",
        labels(&test)
    );
    click(&mut test, "Keep");
    assert!(handles.acts().contains(&Act::Keep(7)));
    assert!(!shows(&test, "Do you want to keep these display settings?"));
}

#[test]
fn a_scale_applies_at_once_without_asking() {
    let (mut test, handles) = open("isle-settings://displays", |_, services| {
        let mut displays = services.displays;
        displays.set(Snapshot {
            available: true,
            state: vec![display()],
        });
    });
    click(&mut test, "100% (default)");
    click(&mut test, "150%");
    assert!(handles.writes().contains(&Write::Set(
        "output[Dell U2723 1].scale".into(),
        Value::Float(1.5)
    )));
    assert!(!shows(&test, "Do you want to keep these display settings?"));
}

#[test]
fn hdr_shows_for_a_screen_that_takes_it_and_asks_to_keep_the_change() {
    let (mut test, handles) = open("isle-settings://displays", |_, services| {
        let mut displays = services.displays;
        displays.set(Snapshot {
            available: true,
            state: vec![display()],
        });
    });
    assert!(!shows(&test, "High Dynamic Range"));

    let mut displays = handles.services().displays;
    displays.set(Snapshot {
        available: true,
        state: vec![isle_ipc::DisplayInfo { hdr_peak: 302., ..display() }],
    });
    settle(&mut test);
    assert!(shows(&test, "High Dynamic Range"), "{:?}", labels(&test));
    assert!(!shows(&test, "SDR Brightness"));
    click_described(&mut test, "High Dynamic Range", "Shows HDR games");
    let configured = handles.acts().into_iter().find_map(|a| match a {
        Act::Configure(json) => Some(json),
        _ => None,
    });
    assert_eq!(configured.as_deref(), Some(r#"{"Dell U2723 1":{"hdr":true}}"#));

    displays.set(Snapshot {
        available: true,
        state: vec![isle_ipc::DisplayInfo { hdr_peak: 302., hdr: true, bit_depth: 8, ..display() }],
    });
    settle(&mut test);
    assert!(shows(&test, "SDR Brightness"), "{:?}", labels(&test));
    assert!(shows(&test, "SDR Colour"), "{:?}", labels(&test));
    assert!(
        labels(&test).iter().any(|l| l.ends_with("Running at 8-bit.")),
        "{:?}",
        labels(&test)
    );
}

#[test]
fn sound_lists_devices_and_makes_one_the_default() {
    let (mut test, handles) = open("isle-settings://sound", |_, services| {
        let mut audio = services.audio;
        audio.set(Snapshot {
            available: true,
            state: Default::default(),
        });
    });
    assert!(shows(&test, "Alert sound"));
    click(&mut test, "Message");
    click(&mut test, "Bell");
    assert!(handles.writes().contains(&Write::Set(
        "notifications.alert-sound".into(),
        Value::Str("bell".into())
    )));
    assert!(handles.acts().contains(&Act::PlaySound("bell".into())));
}

#[test]
fn a_search_result_inside_a_sheet_opens_the_sheet() {
    let (test, _) = open("isle-settings://displays/warmth", |_, services| {
        let mut displays = services.displays;
        displays.set(Snapshot {
            available: true,
            state: vec![display()],
        });
    });
    assert!(shows(&test, "Warmth"), "{:?}", labels(&test));
    assert!(shows(&test, "Less warm"));
}

#[test]
fn control_centre_shows_each_module_with_its_size() {
    let (mut test, handles) = open("isle-settings://control-centre", |_, services| {
        let mut modules = services.modules;
        modules.set(Snapshot {
            available: true,
            state: vec![crate::services::Module {
                id: "dark-mode".into(),
                name: "Dark Mode".into(),
                glyph: "circle-half".into(),
                sizes: vec!["s".into(), "m".into()],
            }],
        });
    });
    assert!(shows(&test, "Dark Mode"));
    click(&mut test, "Don't show");
    click(&mut test, "Small");
    let modules = handles.writes().into_iter().rev().find_map(|w| match w {
        Write::Set(key, Value::List(list)) if key == "control-centre.modules" => Some(list),
        _ => None,
    });
    assert_eq!(
        modules.unwrap().last().map(String::as_str),
        Some("dark-mode:s")
    );
}

#[test]
fn an_apps_notifications_page_writes_its_entry() {
    let (mut test, handles) = open("isle-settings://notifications", |_, services| {
        let mut apps = services.notify_apps;
        apps.set(Snapshot {
            available: true,
            state: vec![("org.mozilla.firefox".into(), "Firefox".into())],
        });
    });
    assert!(
        shows(&test, "Temporary banners, sound, badges"),
        "{:?}",
        labels(&test)
    );
    click(&mut test, "Firefox");
    assert!(shows(&test, "How Firefox's notifications reach you."));
    click_control(&mut test, "Allow notifications");
    assert!(handles.writes().contains(&Write::Set(
        "notification-app[org.mozilla.firefox].allow".into(),
        Value::Bool(false)
    )));
}

#[test]
fn a_hot_corner_is_chosen_in_its_sheet() {
    let (mut test, handles) = open("isle-settings://desktop", |_, _| {});
    click(&mut test, "Hot Corners…");
    assert!(shows(&test, "Apps"), "{:?}", labels(&test));
    click_last(&mut test, "Apps");
    click_last(&mut test, "Lock Screen");
    let writes = handles.writes();
    assert!(
        writes.contains(&Write::Set(
            "hot-corners.bottom-right".into(),
            Value::Str("lock-screen".into())
        )),
        "{writes:?}"
    );
    assert!(writes.contains(&Write::Set(
        "hot-corners.bottom-right-modifiers".into(),
        Value::Str(String::new())
    )));
}

#[test]
fn a_changed_row_resets_to_its_default_from_its_context_menu() {
    let (mut test, handles) = open("isle-settings://accessibility", |desktop, _| {
        desktop.set("appearance.reduce-motion", Value::Bool(true));
    });
    let row = test
        .find(|node, element| {
            Label::try_downcast(element)
                .filter(|label| label.text == "Reduce motion")
                .map(|_| node.layout().area.center())
        })
        .unwrap();
    let cursor = (f64::from(row.x), f64::from(row.y));
    for name in [MouseEventName::MouseDown, MouseEventName::MouseUp] {
        test.send_event(PlatformEvent::Mouse {
            name,
            cursor: cursor.into(),
            button: Some(MouseButton::Right),
            modifiers: Modifiers::empty(),
        });
    }
    settle(&mut test);
    click(&mut test, "Reset to Default");
    assert!(
        handles
            .writes()
            .contains(&Write::Reset("appearance.reduce-motion".into())),
        "{:?}",
        handles.writes()
    );

    // An unchanged row offers nothing.
    let (mut test, _) = open("isle-settings://accessibility", |_, _| {});
    for name in [MouseEventName::MouseDown, MouseEventName::MouseUp] {
        test.send_event(PlatformEvent::Mouse {
            name,
            cursor: cursor.into(),
            button: Some(MouseButton::Right),
            modifiers: Modifiers::empty(),
        });
    }
    settle(&mut test);
    assert!(!shows(&test, "Reset to Default"));
}

#[test]
fn identify_asks_the_compositor() {
    let (mut test, handles) = open("isle-settings://displays", |_, services| {
        let mut displays = services.displays;
        displays.set(Snapshot {
            available: true,
            state: vec![display()],
        });
    });
    click(&mut test, "Identify");
    assert!(handles.acts().contains(&Act::Identify));
}

fn centre_of(test: &TestingRunner, caption: &str) -> (f64, f64) {
    let at = test
        .find(|node, element| {
            Label::try_downcast(element)
                .filter(|label| label.text == caption)
                .map(|_| node.layout().area.center())
        })
        .unwrap_or_else(|| panic!("nothing reads {caption:?}"));
    (f64::from(at.x), f64::from(at.y))
}

#[test]
fn a_dragged_slider_sends_its_last_value_once() {
    let (mut test, handles) = open("isle-settings://appearance", |_, _| {});
    let (clear, y) = centre_of(&test, "Clear");
    let (tinted, _) = centre_of(&test, "Tinted");
    // Along the track between the two words, from its start to its end.
    let (from, to) = (clear + 30., tinted - 30.);
    test.press_cursor((from, y));
    for i in 0..=40 {
        test.move_cursor((from + (to - from) * f64::from(i) / 40., y));
    }
    test.release_cursor((to, y));
    settle(&mut test);
    let glass: Vec<Write> = handles
        .writes()
        .into_iter()
        .filter(|w| w.key() == "appearance.glass")
        .collect();
    assert_eq!(glass.len(), 1, "{glass:?}");
    assert!(matches!(&glass[0], Write::Set(_, Value::Float(v)) if *v > 0.9), "{glass:?}");
}

#[test]
fn stage_manager_turns_on_for_the_desktop_with_focus() {
    let (mut test, handles) = open("isle-settings://desktop", |_, services| {
        let mut desktops = services.desktops;
        let desktop = |index, focus| isle_ipc::DesktopInfo {
            output: "DP-4".into(),
            index,
            current: focus,
            kind: "desktop".into(),
            window: 0,
            windows: 1,
            stage: false,
            focus,
        };
        desktops.set(Snapshot {
            available: true,
            state: vec![desktop(1, false), desktop(2, true)],
        });
    });
    // The group's heading reads the same; the switch's row is the last.
    let row = test
        .find_many(|node, element| {
            Label::try_downcast(element)
                .filter(|label| label.text == "Stage Manager")
                .map(|_| node.layout().area)
        })
        .pop()
        .unwrap();
    let x = (900. - 220.) / 2. + 220. + 600. / 2. - 30.;
    test.click_cursor((x as f64, f64::from(row.center().y)));
    settle(&mut test);
    assert!(handles.acts().contains(&Act::SetStage {
        output: "DP-4".into(),
        index: 2,
        on: true,
    }));
}

fn login_item(id: &str, name: &str, on: bool) -> isle_apps::autostart::LoginItem {
    isle_apps::autostart::LoginItem {
        id: id.into(),
        name: name.into(),
        icon: None,
        source: isle_apps::autostart::Source::Entry,
        on,
        locked: false,
        only_in: Vec::new(),
    }
}

/// The − under a list whose last row reads `last`.
fn click_list_remove(test: &mut TestingRunner, last: &str) {
    let row = test
        .find(|node, element| {
            Label::try_downcast(element)
                .filter(|label| label.text == last)
                .map(|_| node.layout().area)
        })
        .unwrap_or_else(|| panic!("no row {last:?}: {:?}", labels(test)));
    let left = (900. - 220.) / 2. + 220. - 600. / 2.;
    test.click_cursor((left as f64 + 28. + 14., f64::from(row.center().y) + 34.));
    settle(test);
}

#[test]
fn login_items_show_both_groups_and_act_on_them() {
    use isle_apps::autostart::{LoginItems, Source};
    let (mut test, handles) = open("isle-settings://general/open-at-login", |_, services| {
        let mut items = services.login_items;
        let unit = |id: &str, name: &str, locked: bool| isle_apps::autostart::LoginItem {
            source: Source::Unit,
            locked,
            ..login_item(id, name, true)
        };
        items.set(Snapshot {
            available: true,
            state: LoginItems {
                open: vec![login_item("org.app.Mail", "Mail", true)],
                background: vec![
                    login_item("gnome-keyring", "Keyring", true),
                    isle_apps::autostart::LoginItem {
                        only_in: vec!["GNOME".into()],
                        ..login_item("gnomey", "Gnomey", true)
                    },
                    unit("isle-dev-sync.service", "Isle dev sync", true),
                    unit("xremap.service", "xremap", false),
                ],
            },
        });
        let mut apps = services.apps;
        apps.set(Snapshot {
            available: true,
            state: vec![crate::services::App {
                id: "org.app.Chat".into(),
                name: "Chat".into(),
                icon: None,
                listed: true,
                game: false,
            }],
        });
    });
    for text in ["Open at Login", "Mail", "Allow in the Background", "Starts only in GNOME."] {
        assert!(shows(&test, text), "{text}: {:?}", labels(&test));
    }
    click_control(&mut test, "Keyring");
    click_control(&mut test, "xremap");
    click_control(&mut test, "Isle dev sync");
    assert_eq!(
        handles.acts(),
        [
            Act::LoginItem { id: "gnome-keyring".into(), unit: false, on: false },
            Act::LoginItem { id: "xremap.service".into(), unit: true, on: false },
        ],
        "a locked item does not switch"
    );

    click(&mut test, "Mail");
    click_list_remove(&mut test, "Mail");
    assert!(
        handles.acts().contains(&Act::OpenAtLogin { app: "org.app.Mail".into(), on: false }),
        "{:?}",
        handles.acts()
    );
}

#[test]
fn login_items_add_an_app_from_the_picker_and_say_when_there_are_none() {
    let (mut test, handles) = open("isle-settings://general/open-at-login", |_, services| {
        let mut apps = services.apps;
        apps.set(Snapshot {
            available: true,
            state: vec![crate::services::App {
                id: "org.app.Chat".into(),
                name: "Chat".into(),
                icon: None,
                listed: true,
                game: false,
            }],
        });
        let mut items = services.login_items;
        items.set(Snapshot { available: true, state: Default::default() });
    });
    assert!(shows(&test, "No login items"));
    assert!(!shows(&test, "Allow in the Background"));
    let left = (900. - 220.) / 2. + 220. - 600. / 2.;
    let row = test
        .find(|node, element| {
            Label::try_downcast(element)
                .filter(|label| label.text == "No login items")
                .map(|_| node.layout().area)
        })
        .unwrap();
    test.click_cursor((left as f64 + 14., f64::from(row.center().y) + 34.));
    settle(&mut test);
    assert!(shows(&test, "Open at login"), "{:?}", labels(&test));
    click(&mut test, "Chat");
    click(&mut test, "Add");
    assert!(handles.acts().contains(&Act::OpenAtLogin { app: "org.app.Chat".into(), on: true }));
}

#[test]
fn desktop_has_close_windows_and_reopen_apps() {
    let (mut test, handles) = open("isle-settings://desktop", |_, _| {});
    click_described(&mut test, "Close windows when quitting an application", "When on");
    click_described(&mut test, "Reopen apps when logging in", "The apps that were open");
    let writes = handles.writes();
    assert!(writes.contains(&Write::Set(
        "windows.close-windows-when-quitting".into(),
        Value::Bool(true)
    )));
    assert!(writes.contains(&Write::Set("windows.reopen-apps".into(), Value::Bool(false))));
}

fn hold(app: &str, what: &str, why: &str) -> isle_ipc::Hold {
    isle_ipc::Hold { pid: 0, app: app.into(), what: what.into(), why: why.into() }
}

#[test]
fn energy_lists_what_keeps_the_computer_awake_and_lists_an_app_from_its_menu() {
    let (mut test, handles) = open("isle-settings://energy", |_, services| {
        let mut holds = services.holds;
        holds.set(Snapshot {
            available: true,
            state: vec![
                hold("Claude", "sleep", "Working on a task"),
                hold("Claude", "sleep", ""),
                hold("Vivaldi", "idle", "Playing video"),
            ],
        });
        let mut network = services.network;
        network.set(Snapshot { available: true, state: wifi_state() });
    });
    assert!(shows(&test, "Sleep after"));
    assert!(shows(&test, "Never"));
    assert!(shows(&test, "This computer's network devices can't wake it."));
    assert!(shows(&test, "Show the Session Dialog"));
    assert!(shows(&test, "No apps"));
    let count = |test: &TestingRunner, name: &str| labels(test).iter().filter(|l| *l == name).count();
    assert_eq!(count(&test, "Claude"), 1, "one line per app");
    assert!(shows(&test, "Keeps the computer running · Working on a task"), "{:?}", labels(&test));
    assert!(shows(&test, "Keeps the display on · Playing video"));

    click_described(&mut test, "Claude", "Keeps the computer running");
    click_last(&mut test, "Keep the Display On for Claude");
    assert!(
        handles
            .writes()
            .contains(&Write::Set("energy.display-apps".into(), Value::List(vec!["Claude".into()]))),
        "{:?}",
        handles.writes()
    );
}

#[test]
fn energy_says_nothing_holds_when_nothing_does() {
    let (test, _) = open("isle-settings://energy", |_, services| {
        let mut holds = services.holds;
        holds.set(Snapshot { available: true, state: Vec::new() });
    });
    assert!(shows(&test, "Keeping this computer awake"));
    assert!(shows(&test, "Nothing"));
}


fn keychron_mouse(connected: bool) -> isle_keychron::Peripheral {
    isle_keychron::Peripheral {
        product: 0xD056,
        kind: isle_keychron::protocol::Kind::Mouse,
        name: "Keychron M7 8K".into(),
        usb: vec![],
        connected,
        battery: Some(30),
        charging: true,
        mac: None,
        dpi: vec![400, 800, 1600, 3200, 5000],
        stage: Some(2),
        rate_hz: Some(1000),
        seen: Some(1_795_000_000),
    }
}

fn keychron_keyboard(mac: bool) -> isle_keychron::Peripheral {
    isle_keychron::Peripheral {
        product: 0x0861,
        kind: isle_keychron::protocol::Kind::Keyboard,
        name: "Keychron Q6 Max".into(),
        usb: vec![],
        connected: true,
        battery: Some(88),
        charging: true,
        mac: Some(mac),
        dpi: vec![],
        stage: None,
        rate_hz: None,
        seen: Some(1_795_000_000),
    }
}

fn mouse_pane(connected: bool) -> TestingRunner {
    open("isle-settings://mouse", move |_, services| {
        let (mut pointers, mut keychron) = (services.pointers, services.keychron);
        pointers.set(Snapshot {
            available: true,
            state: vec!["Keychron M7 8K".into(), "Valve Software Steam Controller Puck".into()],
        });
        keychron.set(Snapshot {
            available: true,
            state: vec![keychron_mouse(connected)],
        });
    })
    .0
}

#[test]
fn a_keychron_mouse_shows_its_battery_dpi_and_report_rate() {
    let test = mouse_pane(true);
    for text in ["Keychron M7 8K", "30%, charging", "DPI", "1600", "5000", "1000 Hz"] {
        assert!(shows(&test, text), "{text}: {:?}", labels(&test));
    }
    // The other device has no battery or sensor of its own to show.
    assert!(shows(&test, "Valve Software Steam Controller Puck"));
    assert_eq!(labels(&test).iter().filter(|l| *l == "DPI").count(), 1);
}

#[test]
fn an_asleep_mouse_shows_what_it_last_said() {
    let test = mouse_pane(false);
    assert!(shows(&test, "Not connected"), "{:?}", labels(&test));
    assert!(shows(&test, "1000 Hz"));
    let said = format!(
        "As the mouse last reported, at {}. It is asleep or out of range.",
        crate::ui::clock(1_795_000_000)
    );
    assert!(shows(&test, &said), "{:?}", labels(&test));
}

fn keyboard_info(name: &str) -> isle_ipc::KeyboardInfo {
    isle_ipc::KeyboardInfo {
        id: "event9".into(),
        name: name.into(),
        profile: "mac".into(),
        guessed: true,
        swap: false,
        layouts: "gb(mac)".into(),
        model: "pc105".into(),
        remapper: false,
        active: true,
    }
}

#[test]
fn a_keychron_keyboard_says_its_switch_and_battery() {
    let setup = |mac: bool| {
        move |_: Desktop, services: Services| {
            let (mut keyboards, mut keychron) = (services.keyboards, services.keychron);
            keyboards.set(Snapshot {
                available: true,
                state: vec![keyboard_info("Keychron Q6 Max"), keyboard_info("AT Translated Set 2 keyboard")],
            });
            keychron.set(Snapshot {
                available: true,
                state: vec![keychron_keyboard(mac)],
            });
        }
    };
    let (test, _) = open("isle-settings://keyboard", setup(true));
    assert!(shows(&test, "Mac (from its switch)"), "{:?}", labels(&test));
    assert!(shows(&test, "Mac (automatic)"));
    assert!(shows(&test, "88%, charging"));

    let (mut test, _) = open("isle-settings://keyboard", setup(false));
    click(&mut test, "Keychron Q6 Max");
    assert!(
        shows(&test, "Automatic follows the Mac/Windows switch on the keyboard: Windows now."),
        "{:?}",
        labels(&test)
    );
    assert!(shows(&test, "Battery"));
}

fn app(id: &str, name: &str, game: bool) -> crate::services::App {
    crate::services::App { id: id.into(), name: name.into(), icon: None, listed: true, game }
}

fn list_of(handles: &Handles, key: &str) -> Option<Vec<String>> {
    handles.writes().iter().rev().find_map(|w| match w {
        Write::Set(k, Value::List(l)) if k == key => Some(l.clone()),
        _ => None,
    })
}

#[test]
fn while_playing_lists_each_app_with_how_and_its_picker_refuses_games() {
    let (mut test, handles) = open("isle-settings://focus/while-playing", |desktop, services| {
        desktop.set("focus.game-mode-pause", Value::List(vec!["org.mozilla.firefox".into()]));
        desktop.set("focus.game-mode-slow-down", Value::List(vec!["com.discordapp.Discord".into()]));
        let mut apps = services.apps;
        apps.set(Snapshot {
            available: true,
            state: vec![
                app("org.mozilla.firefox", "Firefox", false),
                app("com.discordapp.Discord", "Discord", false),
                app("com.valvesoftware.Steam", "Steam", false),
                app("hades", "Hades", true),
                app("org.app.Chat", "Chat", false),
            ],
        });
        let mut focus = services.focus;
        focus.set(Snapshot {
            available: true,
            state: crate::services::FocusState {
                outside: vec!["com.discordapp.Discord".into()],
                ..Default::default()
            },
        });
    });
    for text in [
        "While playing",
        "Firefox",
        "Discord",
        "Pause",
        "Slow down",
        "Open Discord from Isle to hold it back.",
        "Paused apps stop until you switch to them or the game is no longer in front. An app \
         playing or recording sound is set to Slow down instead.",
    ] {
        assert!(shows(&test, text), "{text}: {:?}", labels(&test));
    }

    // Firefox to Slow down: onto that list first, then off Pause.
    click(&mut test, "Pause");
    click_last(&mut test, "Slow down");
    let writes: Vec<String> = handles.writes().iter().map(|w| w.key().to_owned()).collect();
    assert_eq!(
        writes[writes.len() - 2..],
        ["focus.game-mode-slow-down".to_owned(), "focus.game-mode-pause".to_owned()]
    );
    assert_eq!(list_of(&handles, "focus.game-mode-pause"), Some(vec![]));
    assert_eq!(
        list_of(&handles, "focus.game-mode-slow-down"),
        Some(vec!["com.discordapp.Discord".into(), "org.mozilla.firefox".into()])
    );

    // The picker greys games, launchers and what is listed; a new app goes to Slow down.
    let left = (900. - 220.) / 2. + 220. - 600. / 2.;
    let row = test
        .find(|node, element| {
            Label::try_downcast(element)
                .filter(|label| label.text == "Firefox")
                .map(|_| node.layout().area)
        })
        .unwrap();
    test.click_cursor((left + 14., f64::from(row.center().y) + 34.));
    settle(&mut test);
    for text in ["Hold back while playing", "A game", "Starts games", "Already held back"] {
        assert!(shows(&test, text), "{text}: {:?}", labels(&test));
    }
    let before = handles.writes().len();
    click_last(&mut test, "Steam");
    click_last(&mut test, "Add");
    assert_eq!(handles.writes().len(), before, "a launcher cannot be chosen");
    click_last(&mut test, "Chat");
    click_last(&mut test, "Add");
    assert_eq!(
        list_of(&handles, "focus.game-mode-slow-down"),
        Some(vec![
            "com.discordapp.Discord".into(),
            "org.mozilla.firefox".into(),
            "org.app.Chat".into()
        ])
    );

    // − takes the selected app off its list.
    click(&mut test, "Discord");
    click_list_remove(&mut test, "Firefox");
    assert_eq!(
        list_of(&handles, "focus.game-mode-slow-down"),
        Some(vec!["org.mozilla.firefox".into(), "org.app.Chat".into()])
    );
}

fn sources(proton: isle_vault::State) -> crate::services::Passwords {
    crate::services::Passwords {
        read: true,
        keyring: Some(vec![crate::services::Collection {
            path: "/org/freedesktop/secrets/collection/login".into(),
            label: "Login".into(),
            locked: false,
            items: 142,
        }]),
        proton: Some(proton),
        proton_vaults: 3,
        proton_items: 418,
        ..Default::default()
    }
}

#[test]
fn passwords_shows_autofill_its_shortcut_and_each_sources_actions() {
    use crate::services::PasswordAct;
    let (mut test, handles) = open("isle-settings://general/autofill-enabled", |_, services| {
        let mut passwords = services.passwords;
        passwords.set(Snapshot { available: true, state: sources(isle_vault::State::Ready) });
    });
    assert!(shows(&test, "AutoFill Passwords"), "{:?}", labels(&test));
    assert!(shows(&test, "⌘\\"));
    assert!(shows(&test, "Unlocked · 142 items"));
    assert!(shows(&test, "Signed in · 3 vaults, 418 items"));
    click_last(&mut test, "Lock");
    assert!(handles.acts().contains(&Act::Passwords(PasswordAct::ProtonLock)), "{:?}", handles.acts());
    click(&mut test, "Sign Out…");
    click_last(&mut test, "Sign Out");
    assert!(handles.acts().contains(&Act::Passwords(PasswordAct::ProtonSignOut)));
    click(&mut test, "Lock");
    assert!(handles.acts().contains(&Act::Passwords(PasswordAct::Keyring {
        path: "/org/freedesktop/secrets/collection/login".into(),
        lock: true,
    })));

    let mut passwords = handles.services().passwords;
    passwords.set(Snapshot { available: true, state: sources(isle_vault::State::Locked) });
    settle(&mut test);
    assert!(shows(&test, "Locked. Unlock it in Keychain to use it."));
    click(&mut test, "Unlock…");
    assert!(shows(&test, "Enter your Proton Pass lock code."));
    passwords.set(Snapshot { available: true, state: sources(isle_vault::State::SignedOut) });
    settle(&mut test);
    click(&mut test, "Cancel");
    click(&mut test, "Sign In…");
    assert!(handles.acts().contains(&Act::Passwords(PasswordAct::ProtonSignIn)));
    passwords.set(Snapshot { available: true, state: sources(isle_vault::State::Absent) });
    settle(&mut test);
    assert!(shows(&test, "Install Proton Pass's command-line tool to use it here."));
}

#[test]
fn passwords_lists_each_skipped_app_once() {
    let (test, _) = open("isle-settings://general/autofill-enabled", |desktop, services| {
        let mut apps = services.apps;
        apps.set(Snapshot {
            available: true,
            state: vec![crate::services::App {
                id: "firefox".into(),
                name: "Firefox".into(),
                icon: None,
                listed: true,
                game: false,
            }],
        });
        desktop.set("autofill.skip", Value::List(vec!["firefox".into(), "org.mozilla.firefox".into(), "chromium".into(), "isle.test.Other".into()]));
    });
    // Chromium isn't installed and is a default; the test app stands for itself.
    assert!(shows(&test, "Firefox"), "{:?}", labels(&test));
    assert!(!shows(&test, "chromium"));
    assert!(shows(&test, "isle.test.Other"));
    assert_eq!(labels(&test).iter().filter(|l| *l == "Firefox").count(), 1);
}

fn vpn_state(account: isle_network::services::Account) -> isle_network::services::Services {
    use isle_network::services::{Server, Service, provider};
    let options = provider("proton").unwrap().options();
    let setting = |key: &str, value: &str| {
        isle_network::services::setting(options, key, value, value == "Upgrade to enable")
    };
    let mut dns = setting("custom-dns", "on  [1.1.1.1]");
    dns.shown = Some("1.1.1.1".into());
    isle_network::services::Services {
        all: vec![Service {
            id: "proton".into(),
            account,
            server: Some(Server {
                name: "CH#12".into(),
                location: "Zürich, Switzerland".into(),
                load: Some(23),
                protocol: None,
            }),
            countries: Vec::new(),
            settings: vec![
                setting("kill-switch", "off"),
                setting("netshield", "malware-only"),
                setting("port-forwarding", "Upgrade to enable"),
                dns,
            ],
            error: None,
        }],
    }
}

fn vpn_network() -> isle_network::State {
    use isle_network::{Link, Vpn};
    let vpn = |name: &str, kind: &str, service: Option<&str>| Vpn {
        path: format!("/saved/{name}"),
        name: name.into(),
        link: Link::Disconnected,
        active: None,
        service: service.map(str::to_owned),
        kind: kind.into(),
    };
    isle_network::State {
        vpns: vec![
            vpn("office", "OpenVPN", None),
            vpn("ProtonVPN CH#12", "WireGuard", Some("proton")),
        ],
        ..wifi_state()
    }
}

#[test]
fn vpn_shows_protons_card_and_options_and_its_connections() {
    use isle_network::services::Account;
    let (mut test, handles) = open("isle-settings://vpn", |_, services| {
        let (mut network, mut vpn) = (services.network, services.vpn);
        network.set(Snapshot { available: true, state: vpn_network() });
        vpn.set(Snapshot { available: true, state: vpn_state(Account::SignedIn("alex".into())) });
    });
    for text in [
        "Proton VPN",
        "alex · Connected to CH#12, Zürich · 23% load",
        "Proton VPN options",
        "Kill switch",
        "Malware",
        "Needs a paid plan",
        "1.1.1.1",
        "Connections",
        "office",
    ] {
        assert!(shows(&test, text), "{text}: {:?}", labels(&test));
    }
    assert!(!shows(&test, "ProtonVPN CH#12"), "Proton's own tunnel is its card's");
    click_described(&mut test, "Kill switch", "Blocks the internet");
    assert!(
        handles.acts().contains(&Act::VpnSet {
            service: "proton".into(),
            key: "kill-switch".into(),
            value: "standard".into()
        }),
        "{:?}",
        handles.acts()
    );
    click(&mut test, "Sign Out…");
    assert!(shows(&test, "Sign out of Proton VPN?"));
    click_last(&mut test, "Sign Out");
    assert!(handles.acts().contains(&Act::VpnSignOut("proton".into())));
    assert!(!shows(&test, "Sign out of Proton VPN?"));

    // An import: the new connection is marked; a refused file says why until OK.
    let mut imported = handles.services().imported;
    imported.set(Some(crate::services::Imported::Added("office".into())));
    settle(&mut test);
    assert!(shows(&test, "New"));
    imported.set(Some(crate::services::Imported::Refused(isle_network::import::Refused {
        file: "my-travel-tunnel.conf".into(),
        why: "A WireGuard file's name becomes its network's name.".into(),
    })));
    settle(&mut test);
    assert!(shows(&test, "“my-travel-tunnel.conf” can't be imported"), "{:?}", labels(&test));
    click(&mut test, "OK");
    assert!(!shows(&test, "“my-travel-tunnel.conf” can't be imported"));
    assert!(shows(&test, "Add VPN Configuration"));
}

#[test]
fn vpn_signed_out_offers_sign_in_and_hides_the_options() {
    use isle_network::services::Account;
    let (mut test, handles) = open("isle-settings://vpn", |_, services| {
        let (mut network, mut vpn) = (services.network, services.vpn);
        network.set(Snapshot { available: true, state: vpn_network() });
        vpn.set(Snapshot { available: true, state: vpn_state(Account::Lapsed("alex".into())) });
    });
    assert!(shows(&test, "Your sign-in has lapsed. Sign in again to connect."));
    assert!(!shows(&test, "Proton VPN options"));
    click(&mut test, "Sign In…");
    assert!(handles.acts().contains(&Act::VpnSignIn("proton".into())));
}

#[test]
fn on_demand_trusts_the_network_in_use_as_it_turns_on() {
    use isle_network::services::Account;
    let (mut test, handles) = open("isle-settings://vpn", |_, services| {
        let (mut network, mut vpn) = (services.network, services.vpn);
        network.set(Snapshot { available: true, state: vpn_network() });
        vpn.set(Snapshot { available: true, state: vpn_state(Account::SignedIn("alex".into())) });
    });
    assert!(shows(&test, "On demand"));
    assert!(!shows(&test, "Trusted networks"));
    click_described(&mut test, "Connect on networks you don't trust", "Connects when");
    let writes = handles.writes();
    assert!(
        writes.contains(&Write::Set("vpn.trusted-networks".into(), Value::List(vec!["Home".into()]))),
        "{writes:?}"
    );
    assert!(writes.contains(&Write::Set("vpn.on-demand".into(), Value::Bool(true))), "{writes:?}");
    assert!(shows(&test, "Trusted networks"), "{:?}", labels(&test));
    assert!(shows(&test, "Proton VPN · Fastest"));
    assert!(shows(&test, "Home"));
}

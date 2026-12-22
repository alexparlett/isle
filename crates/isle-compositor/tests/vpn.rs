//! VPN in Control Centre, the island and Spotlight: Proton VPN's places beside
//! NetworkManager's own connections, against a fake `protonvpn` and NetworkManager.
#![cfg(feature = "test-hooks")]

mod common;

use common::{Isle, keys::*, wait_until};
use isle_fakes::{
    network::{NetworkManager, Saved},
    protonvpn::{ProtonVpn, Session},
};
use isle_ipc::notifications::NotificationsProxy;

const SPACE: u32 = 57;
const RETURN: u32 = 28;

async fn start(name: &str, session: Session) -> (Isle, ProtonVpn) {
    start_slow(name, session, 0.).await
}

/// Isle with the fake, whose every call answers `delay` seconds late from the first.
async fn start_slow(name: &str, session: Session, delay: f32) -> (Isle, ProtonVpn) {
    let dir = std::env::temp_dir().join(format!("isle-vpn-fake-{name}-{}", std::process::id()));
    let fake = ProtonVpn::write(
        &dir,
        session,
        &[
            ("CH", "Switzerland", &["Geneva", "Zürich"]),
            ("NL", "Netherlands", &["Amsterdam"]),
        ],
    );
    fake.slow(delay);
    let program = fake.program.to_string_lossy().into_owned();
    let isle = Isle::start_env(
        name,
        "wallpaper {\n    source \"#1c1c1f\"\n}\n",
        |_| {},
        move |_| vec![("ISLE_PROTONVPN".into(), program)],
    )
    .await;
    (isle, fake)
}

async fn network(isle: &Isle) -> NetworkManager {
    let nm = NetworkManager::start(
        &isle.system_address(),
        vec![],
        vec![Saved::Vpn("office".into())],
    )
    .await
    .unwrap();
    wait_until(|| async { isle.services().await["network"]["available"] == true }).await;
    nm
}

fn row<'a>(rows: &'a [serde_json::Value], id: &str) -> Option<&'a serde_json::Value> {
    rows.iter().find(|r| r["id"] == id)
}

async fn head(isle: &Isle) -> serde_json::Value {
    row(&isle.rows().await, "proton")
        .cloned()
        .unwrap_or_default()
}

async fn state(isle: &Isle) -> String {
    isle.module("vpn").await["state"]
        .as_str()
        .unwrap_or("")
        .to_owned()
}

async fn alts(isle: &Isle) -> Vec<String> {
    isle.island_output().await["alts"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

async fn notices(isle: &Isle) -> Vec<serde_json::Value> {
    let text = NotificationsProxy::new(&isle.bus)
        .await
        .unwrap()
        .list()
        .await
        .unwrap();
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    v["entries"].as_array().cloned().unwrap_or_default()
}

fn code(c: char) -> u32 {
    const ROWS: [(&str, u32); 3] = [("qwertyuiop", 16), ("asdfghjkl", 30), ("zxcvbnm", 44)];
    if c == ' ' {
        return SPACE;
    }
    ROWS.iter()
        .find_map(|(row, first)| row.find(c).map(|i| first + i as u32))
        .unwrap()
}

async fn spotlight(isle: &Isle) -> serde_json::Value {
    serde_json::from_str(&isle.test().await.spotlight().await.unwrap()).unwrap()
}

/// Spotlight opened on `text`, its rows' titles and details once they settle.
async fn search(isle: &Isle, text: &str) -> Vec<(String, String)> {
    let test = isle.test().await;
    test.key(SUPER, true).await.unwrap();
    test.key(SPACE, true).await.unwrap();
    test.key(SPACE, false).await.unwrap();
    test.key(SUPER, false).await.unwrap();
    for c in text.chars() {
        test.key(code(c), true).await.unwrap();
        test.key(code(c), false).await.unwrap();
    }
    wait_until(|| async { spotlight(isle).await["text"] == text }).await;
    spotlight(isle).await["lines"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|l| {
            Some((
                l["title"].as_str()?.to_owned(),
                l["detail"].as_str().unwrap_or("").to_owned(),
            ))
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn proton_connects_from_its_places_and_reconnects_the_last_used() {
    let (isle, fake) = start("vpn-places", Session::SignedIn).await;
    let nm = network(&isle).await;
    isle.open_panel(Some("vpn")).await;
    wait_until(|| async { row(&isle.rows().await, "proton:fastest").is_some() }).await;
    assert_eq!(state(&isle).await, "Not connected");
    let rows = isle.rows().await;
    assert_eq!(head(&isle).await["detail"], "Not connected");
    assert!(row(&rows, "proton:countries").is_some());
    let office = rows.iter().find(|r| r["label"] == "office").unwrap();
    assert_eq!(office["detail"], "OpenVPN");
    assert!(rows.iter().all(|r| r["label"] != "Recent"));

    // All Countries: a country folds its fastest server and its cities, read when opened.
    isle.panel(serde_json::json!({ "page": "vpn/proton:countries" }))
        .await;
    wait_until(|| async { row(&isle.rows().await, "proton:country:CH").is_some() }).await;
    assert_eq!(isle.rows().await[0]["id"], "search");
    isle.panel(serde_json::json!({ "expand": ["vpn", "proton:country:CH"] }))
        .await;
    wait_until(|| async {
        let rows = isle.rows().await;
        let ch = row(&rows, "proton:country:CH").cloned().unwrap_or_default();
        ch["open"] == true && ch["rows"].as_array().is_some_and(|r| r.len() == 3)
    })
    .await;
    let ch = row(&isle.rows().await, "proton:country:CH").cloned().unwrap();
    let labels: Vec<&str> = ch["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["label"].as_str().unwrap())
        .collect();
    assert_eq!(labels, ["Fastest in Switzerland", "Geneva", "Zürich"]);
    assert!(fake.calls().contains(&"cities list CH".to_owned()));

    // The search narrows to a city and opens its country.
    isle.panel(serde_json::json!({ "type": ["vpn", "search", "zür"] }))
        .await;
    wait_until(|| async {
        let rows = isle.rows().await;
        rows.len() == 2
            && rows[1]["id"] == "proton:country:CH"
            && rows[1]["rows"].as_array().is_some_and(|r| r.len() == 1)
    })
    .await;

    // A city of a country not opened yet is found too: the search reads every country's.
    isle.panel(serde_json::json!({ "type": ["vpn", "search", "amster"] }))
        .await;
    wait_until(|| async {
        let rows = isle.rows().await;
        row(&rows, "proton:country:NL")
            .is_some_and(|nl| nl["open"] == true && nl["rows"][0]["id"] == "proton:city:NL:Amsterdam")
    })
    .await;

    isle.panel(serde_json::json!({ "choose": ["vpn", "proton:city:CH:Zürich"] }))
        .await;
    wait_until(|| async { state(&isle).await == "Proton · Zürich" }).await;
    assert!(fake.calls().contains(&"connect --city Zürich".to_owned()));
    wait_until(|| async {
        alts(&isle)
            .await
            .contains(&"VPN: Proton, Zürich".to_owned())
    })
    .await;
    assert!(isle.glyphs().await.contains(&"vpn".to_owned()));

    isle.panel(serde_json::json!({ "page": "vpn" })).await;
    wait_until(|| async {
        head(&isle).await["detail"] == "Connected to CH#12, Zürich · 23% load"
    })
    .await;
    let rows = isle.rows().await;
    let recent = row(&rows, "proton:recent:0").unwrap();
    assert_eq!(recent["label"], "Zürich, Switzerland");
    assert_eq!(recent["checked"], true);
    assert_eq!(
        isle.services().await["vpn-memory"]["last"],
        serde_json::json!({ "service": {
            "service": "proton",
            "place": { "city": { "name": "Zürich", "code": "CH", "country": "Switzerland" } }
        } })
    );

    // The switch disconnects, and connects the last used again.
    isle.panel(serde_json::json!({ "toggle": "vpn" })).await;
    wait_until(|| async { state(&isle).await == "Not connected" }).await;
    wait_until(|| async { head(&isle).await["detail"] == "Not connected · last used Zürich" })
        .await;
    assert!(!isle.glyphs().await.contains(&"vpn".to_owned()));
    isle.panel(serde_json::json!({ "toggle": "vpn" })).await;
    wait_until(|| async { state(&isle).await == "Proton · Zürich" }).await;
    let connects = |calls: Vec<String>| {
        calls
            .iter()
            .filter(|c| *c == "connect --city Zürich")
            .count()
    };
    assert_eq!(connects(fake.calls()), 2);

    // Dropped with the kill switch on: said on the card, with Reconnect.
    nm.drop_tunnel().await.unwrap();
    nm.kill_switch(true).await.unwrap();
    wait_until(|| async { state(&isle).await == "Kill switch on" }).await;
    assert_eq!(isle.module("vpn").await["on"], true);
    let card = head(&isle).await;
    assert_eq!(card["button"], "Reconnect");
    assert_eq!(card["detail"], "Dropped. The internet is blocked.");
    assert!(isle.glyphs().await.contains(&"vpn".to_owned()));
    isle.panel(serde_json::json!({ "choose": ["vpn", "proton"] }))
        .await;
    wait_until(|| async { connects(fake.calls()) == 3 }).await;
    wait_until(|| async { state(&isle).await == "Proton · Zürich" }).await;
    nm.kill_switch(false).await.unwrap();

    // NetworkManager's own: connected from its row, and the last used after it.
    isle.panel(serde_json::json!({ "toggle": "vpn" })).await;
    wait_until(|| async { state(&isle).await == "Not connected" }).await;
    let office = isle
        .rows()
        .await
        .into_iter()
        .find(|r| r["label"] == "office")
        .unwrap();
    isle.panel(serde_json::json!({ "choose": ["vpn", office["id"]] }))
        .await;
    wait_until(|| async { nm.vpn_active() }).await;
    wait_until(|| async { state(&isle).await == "office" }).await;
    wait_until(|| async { alts(&isle).await.contains(&"VPN: office".to_owned()) }).await;
    isle.panel(serde_json::json!({ "toggle": "vpn" })).await;
    wait_until(|| async { !nm.vpn_active() }).await;
    wait_until(|| async { state(&isle).await == "Not connected" }).await;
    isle.panel(serde_json::json!({ "toggle": "vpn" })).await;
    wait_until(|| async { nm.vpn_active() }).await;
    wait_until(|| async { state(&isle).await == "office" }).await;
    assert_eq!(connects(fake.calls()), 3);
    isle.panel(serde_json::json!({ "toggle": "vpn" })).await;
    wait_until(|| async { !nm.vpn_active() }).await;
    wait_until(|| async { state(&isle).await == "Not connected" }).await;

    // Spotlight: the last used, each country, and Disconnect while connected.
    let found = search(&isle, "connect vpn").await;
    assert!(found.contains(&("Connect VPN".into(), "office".into())));
    assert!(found.contains(&(
        "Connect VPN to Switzerland".into(),
        "Proton VPN · fastest server there".into()
    )));
    assert!(found.iter().all(|(t, _)| t != "Disconnect VPN"));
    // Escape clears the text, then closes.
    let test = isle.test().await;
    for _ in 0..2 {
        test.key(1, true).await.unwrap();
        test.key(1, false).await.unwrap();
    }
    wait_until(|| async { spotlight(&isle).await["open"] == false }).await;
    let found = search(&isle, "netherlands").await;
    assert_eq!(
        found.first().map(|f| f.0.as_str()),
        Some("Connect VPN to Netherlands")
    );
    test.key(RETURN, true).await.unwrap();
    test.key(RETURN, false).await.unwrap();
    wait_until(|| async { fake.calls().contains(&"connect --country NL".to_owned()) }).await;
    wait_until(|| async {
        alts(&isle)
            .await
            .contains(&"VPN: Proton, Amsterdam".to_owned())
    })
    .await;
    let found = search(&isle, "disconnect vpn").await;
    assert_eq!(found.first().map(|f| f.0.as_str()), Some("Disconnect VPN"));
    test.key(RETURN, true).await.unwrap();
    test.key(RETURN, false).await.unwrap();
    wait_until(|| async { fake.calls().contains(&"disconnect".to_owned()) }).await;
    wait_until(|| async { !isle.glyphs().await.contains(&"vpn".to_owned()) }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_vpn_connected_outside_control_centre_is_the_last_used() {
    let (isle, fake) = start("vpn-outside", Session::SignedIn).await;
    let nm = network(&isle).await;
    isle.open_panel(Some("vpn")).await;
    wait_until(|| async { state(&isle).await == "Not connected" }).await;
    let last = || async { isle.services().await["vpn-memory"]["last"].clone() };

    // Proton's own tool: remembered by the server its status names.
    fake.connected("NL#12", "Amsterdam, Netherlands");
    nm.tunnel("NL#12", true).await.unwrap();
    wait_until(|| async { last().await
            == serde_json::json!({ "service": { "service": "proton", "place": { "server": "NL#12" } } }) })
        .await;
    fake.connected("", "");
    nm.tunnel("NL#12", false).await.unwrap();
    wait_until(|| async { state(&isle).await == "Not connected" }).await;

    // NetworkManager's own, switched on in Settings.
    nm.set_vpn("office", true).await.unwrap();
    wait_until(|| async { last().await == serde_json::json!({ "connection": "office" }) }).await;
    nm.set_vpn("office", false).await.unwrap();
    wait_until(|| async { state(&isle).await == "Not connected" }).await;
    let found = search(&isle, "connect vpn").await;
    assert!(found.contains(&("Connect VPN".into(), "office".into())));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_lapsed_sign_in_is_said_once_and_signed_out_offers_sign_in() {
    let (isle, fake) = start("vpn-lapse", Session::SignedIn).await;
    let _nm = network(&isle).await;
    isle.open_panel(Some("vpn")).await;
    wait_until(|| async { row(&isle.rows().await, "proton:fastest").is_some() }).await;

    // A connect refused with a 401 reads the account again and finds the lapse.
    fake.set(Session::Lapsed);
    isle.panel(serde_json::json!({ "choose": ["vpn", "proton:fastest"] }))
        .await;
    wait_until(|| async { head(&isle).await["button"] == "Sign In…" }).await;
    let said = || async {
        notices(&isle)
            .await
            .iter()
            .filter(|n| n["summary"] == "Proton VPN needs you to sign in")
            .count()
    };
    wait_until(|| async { said().await == 1 }).await;
    assert!(row(&isle.rows().await, "proton:fastest").is_none());
    assert_eq!(head(&isle).await["detail"], "Your sign-in has lapsed.");
    assert!(
        isle.rows().await.iter().all(|r| r["status"].is_null()),
        "the head says it; no error row"
    );

    // Read again while still lapsed: not said a second time.
    isle.panel(serde_json::json!({ "choose": ["vpn", "proton:fastest"] }))
        .await;
    tokio::time::sleep(std::time::Duration::from_millis(800)).await;
    assert_eq!(said().await, 1);

    fake.set(Session::SignedOut);
    isle.panel(serde_json::json!({ "choose": ["vpn", "proton:fastest"] }))
        .await;
    wait_until(|| async { head(&isle).await["detail"] == "Sign in to connect." }).await;
    assert_eq!(head(&isle).await["button"], "Sign In…");
    // NetworkManager's connections still show and work.
    assert!(isle.rows().await.iter().any(|r| r["label"] == "office"));

    // Signed in elsewhere, in Settings say: the page reads the account again as it opens.
    fake.set(Session::SignedIn);
    isle.panel(serde_json::json!({ "page": null })).await;
    isle.panel(serde_json::json!({ "page": "vpn" })).await;
    wait_until(|| async { row(&isle.rows().await, "proton:fastest").is_some() }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn typing_in_the_countries_search_keeps_the_field() {
    let (isle, _fake) = start("vpn-search", Session::SignedIn).await;
    let _nm = network(&isle).await;
    isle.open_panel(Some("vpn")).await;
    wait_until(|| async { row(&isle.rows().await, "proton:countries").is_some() }).await;
    isle.panel(serde_json::json!({ "page": "vpn/proton:countries" }))
        .await;
    wait_until(|| async { row(&isle.rows().await, "proton:country:CH").is_some() }).await;
    isle.panel_settled().await;
    // The search field, the page's first row, centred under the panel's head.
    let test = isle.test().await;
    test.pointer_to(960.0, 137.0).await.unwrap();
    test.button(0x110, true).await.unwrap();
    test.button(0x110, false).await.unwrap();
    let search = || async {
        let rows = isle.rows().await;
        rows.first()
            .and_then(|r| r["search"].as_str())
            .unwrap_or("")
            .to_owned()
    };
    // Each letter narrows the rows and so the panel's height, which must not rebuild the field.
    for (code, text) in [(44, "z"), (22, "zu"), (19, "zur")] {
        test.key(code, true).await.unwrap();
        test.key(code, false).await.unwrap();
        wait_until(|| async { search().await == text }).await;
    }
}

async fn set(isle: &Isle, key: &str, value: zbus::zvariant::Value<'_>) {
    let settings = isle_ipc::settings::SettingsProxy::new(&isle.bus)
        .await
        .unwrap();
    settings.set(key, &value).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn on_demand_connects_on_an_untrusted_network_and_disconnects_on_a_trusted_one() {
    use isle_fakes::network::Ap;
    let (isle, fake) = start("vpn-demand", Session::SignedIn).await;
    let ap = |ssid: &str| Ap {
        ssid: ssid.into(),
        strength: 70,
        secured: true,
    };
    let nm = NetworkManager::start(
        &isle.system_address(),
        vec![ap("Home"), ap("Café")],
        vec![Saved::Wifi("Home".into()), Saved::Wifi("Café".into())],
    )
    .await
    .unwrap();
    wait_until(|| async { isle.services().await["network"]["available"] == true }).await;
    wait_until(|| async { fake.calls().iter().any(|c| c.starts_with("countries")) }).await;
    let connects = || {
        fake.calls()
            .iter()
            .filter(|c| c.starts_with("connect"))
            .count()
    };
    isle.open_panel(Some("vpn")).await;

    // Turned on at Home, which is trusted: nothing connects.
    set(
        &isle,
        "vpn.trusted-networks",
        vec!["Home".to_owned()].into(),
    )
    .await;
    set(&isle, "vpn.on-demand", true.into()).await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert_eq!(connects(), 0);

    // The café's network is not trusted: Proton connects to Fastest.
    nm.join_wifi(Some("Café")).await.unwrap();
    wait_until(|| async { connects() == 1 }).await;
    assert_eq!(
        fake.calls()
            .iter()
            .rfind(|c| c.starts_with("connect"))
            .unwrap(),
        "connect"
    );
    wait_until(|| async { state(&isle).await.starts_with("Proton") }).await;

    // Disconnected by hand: it stays so while the network is the same.
    isle.panel(serde_json::json!({ "toggle": "vpn" })).await;
    wait_until(|| async { fake.calls().iter().any(|c| c == "disconnect") }).await;
    nm.changed().await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert_eq!(connects(), 1);

    // Back home: what on demand connected is disconnected; on the café again, it connects.
    nm.join_wifi(Some("Café")).await.unwrap();
    nm.join_wifi(Some("Home")).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    nm.join_wifi(Some("Café")).await.unwrap();
    wait_until(|| async { connects() == 2 }).await;
    let disconnects = || fake.calls().iter().filter(|c| *c == "disconnect").count();
    nm.join_wifi(Some("Home")).await.unwrap();
    wait_until(|| async { disconnects() == 2 }).await;

    // A wire counts as trusted; the chosen VPN can be a country.
    set(&isle, "vpn.on-demand-vpn", "proton:nl".into()).await;
    nm.join_wifi(Some("Café")).await.unwrap();
    wait_until(|| async { fake.calls().iter().any(|c| c == "connect --country NL") }).await;
    nm.plug_cable().await.unwrap();
    wait_until(|| async { disconnects() == 3 }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slow_cli_holds_no_frame_and_networkmanager_rows_come_at_once() {
    let (isle, fake) = start_slow("vpn-bars", Session::SignedIn, 1.).await;
    let quiet = isle.log().len();
    let nm = network(&isle).await;
    isle.open_panel(Some("vpn")).await;

    // NetworkManager's rows draw while Proton has not yet answered.
    let opened = std::time::Instant::now();
    wait_until(|| async { isle.rows().await.iter().any(|r| r["label"] == "office") }).await;
    assert!(opened.elapsed() < std::time::Duration::from_millis(1500));
    assert!(
        row(&isle.rows().await, "proton:fastest").is_none(),
        "Proton answered early"
    );
    // Proton's reads run one after another, each a second late here.
    for _ in 0..3 {
        if row(&isle.rows().await, "proton:fastest").is_some() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    }
    wait_until(|| async { row(&isle.rows().await, "proton:fastest").is_some() }).await;

    // A connect waiting on the CLI leaves the island drawing.
    isle.panel(serde_json::json!({ "choose": ["vpn", "proton:fastest"] }))
        .await;
    wait_until(|| async { fake.calls().iter().any(|c| c == "connect") }).await;
    let asked = std::time::Instant::now();
    isle.island_output().await;
    assert!(asked.elapsed() < std::time::Duration::from_millis(500));

    // The glyph follows NetworkManager's tunnel on the next frame, not the CLI's answer.
    nm.tunnel("ProtonVPN CH#12", true).await.unwrap();
    let up = std::time::Instant::now();
    wait_until(|| async { isle.glyphs().await.iter().any(|g| g == "vpn") }).await;
    assert!(up.elapsed() < std::time::Duration::from_millis(500));

    // No main-loop work the worker sent waited on the CLI.
    let stalls = isle.job_stalls_since(quiet);
    assert!(stalls.is_empty(), "{stalls:?}");
}

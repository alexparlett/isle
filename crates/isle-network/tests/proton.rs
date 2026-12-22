//! Proton VPN against a fake `protonvpn` and a fake NetworkManager on a private system bus:
//! the account, places and options read; a connect's tunnel seen through NetworkManager as
//! Proton's; the kill switch holding after a drop; a lapsed session.

use std::{process::Command, time::Duration};

use isle_bus::Snapshot;
use isle_fakes::{
    network::{NetworkManager, Saved},
    protonvpn::{ProtonVpn, Session},
};
use isle_network::{
    Link,
    services::{Account, Place, Service, Services, proton},
};
use tokio::sync::watch::Receiver;

static UNREAD: std::sync::LazyLock<Service> = std::sync::LazyLock::new(Default::default);

fn proton(s: &Services) -> &Service {
    s.get("proton").unwrap_or(&UNREAD)
}

fn private_bus() -> (String, i32) {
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
    (
        lines.next().unwrap().to_owned(),
        lines.next().unwrap().trim().parse().unwrap(),
    )
}

async fn until<T: Clone>(rx: &mut Receiver<Snapshot<T>>, what: &str, ok: impl Fn(&T) -> bool) -> T {
    let wait = async {
        loop {
            {
                let s = rx.borrow_and_update();
                if s.available && ok(&s.state) {
                    return s.state.clone();
                }
            }
            rx.changed().await.unwrap();
        }
    };
    tokio::time::timeout(Duration::from_secs(20), wait)
        .await
        .unwrap_or_else(|_| panic!("waited for {what}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn proton_is_read_connected_and_dropped_through_network_manager() {
    let (address, pid) = private_bus();
    let dir = std::env::temp_dir().join(format!("isle-proton-{}", std::process::id()));
    let fake = ProtonVpn::write(
        &dir,
        Session::SignedIn,
        &[
            ("CH", "Switzerland", &["Geneva", "Zürich"]),
            ("NL", "Netherlands", &["Amsterdam"]),
        ],
    );
    // One test in this binary, before any connection: the variables are set once.
    unsafe {
        std::env::set_var("DBUS_SYSTEM_BUS_ADDRESS", &address);
        std::env::set_var("ISLE_PROTONVPN", &fake.program);
    }
    let nm = NetworkManager::start(&address, vec![], vec![Saved::Vpn("office".into())])
        .await
        .unwrap();

    let (net_pub, mut net) = isle_bus::snapshot::<isle_network::State>();
    tokio::spawn(isle_network::watch(net_pub));
    let (svc_pub, mut svc) = isle_bus::snapshot::<Services>();
    tokio::spawn(isle_network::services::watch(svc_pub));

    let s = until(&mut svc, "the account and places", |s| {
        !proton(&s).countries.is_empty()
    })
    .await;
    assert_eq!(
        proton(&s).account,
        Account::SignedIn("alex@proton.example".into())
    );
    let codes: Vec<&str> = proton(&s).countries.iter().map(|c| c.code.as_str()).collect();
    assert_eq!(codes, ["CH", "NL"]);
    assert_eq!(proton(&s).settings.len(), 8);
    assert_eq!(proton(&s).server, None);

    isle_network::services::want_cities("proton", "CH");
    let s = until(&mut svc, "Switzerland's cities", |s| {
        proton(&s).countries[0].cities.is_some()
    })
    .await;
    assert_eq!(
        proton(&s).countries[0].cities.as_deref(),
        Some(&["Geneva".to_owned(), "Zürich".to_owned()][..])
    );

    let zurich = Place::City {
        name: "Zürich".into(),
        code: "CH".into(),
        country: "Switzerland".into(),
    };
    proton::connect(&zurich).await.unwrap();
    let n = until(&mut net, "Proton's tunnel", |n| {
        n.vpns.iter().any(|v| v.service.is_some())
    })
    .await;
    let tunnel = n.vpns.iter().find(|v| v.service.is_some()).unwrap();
    assert_eq!(tunnel.service.as_deref(), Some("proton"));
    assert_eq!(tunnel.name, "ProtonVPN CH#12");
    assert_eq!(tunnel.link, Link::Connected);
    assert!(
        n.vpns
            .iter()
            .any(|v| v.name == "office" && v.service.is_none())
    );
    let s = until(&mut svc, "the server", |s| proton(&s).server.is_some()).await;
    let server = proton(&s).server.clone().unwrap();
    assert_eq!(server.name, "CH#12");
    assert_eq!(server.place(), "Zürich");
    assert_eq!(server.load, Some(23));

    proton::set("kill-switch", "standard").await.unwrap();
    assert_eq!(fake.setting("kill-switch").as_deref(), Some("standard"));
    until(&mut svc, "the kill switch's setting", |s| {
        proton(&s)
            .settings
            .iter()
            .any(|x| x.key == "kill-switch" && x.value == "standard")
    })
    .await;

    nm.drop_tunnel().await.unwrap();
    nm.kill_switch(true).await.unwrap();
    let n = until(&mut net, "the kill switch holding", |n| n.kill_switch.is_some()).await;
    let tunnel = n
        .vpns
        .iter()
        .find(|v| v.service.is_some())
        .expect("a dropped tunnel stays");
    assert_eq!(tunnel.link, Link::Disconnected);
    assert!(
        n.vpns
            .iter()
            .all(|v| !v.name.starts_with("pvpn-killswitch")),
        "the kill switch is not a VPN"
    );
    until(&mut svc, "no server", |s| proton(&s).server.is_none()).await;

    nm.kill_switch(false).await.unwrap();
    proton::disconnect().await.unwrap();
    until(&mut net, "the tunnel gone", |n| {
        n.kill_switch.is_none() && n.vpns.iter().all(|v| v.service.is_none())
    })
    .await;

    proton::connect(&Place::Fastest).await.unwrap();
    until(&mut net, "Fastest's tunnel", |n| {
        n.vpns.iter().any(|v| v.service.is_some())
    })
    .await;
    proton::disconnect().await.unwrap();

    fake.refuse("Error: Invalid country code 'XX'. Please use a valid country code.");
    let refused = proton::connect(&Place::Country {
        code: "XX".into(),
        name: "Nowhere".into(),
    })
    .await;
    assert_eq!(
        refused,
        Err("Invalid country code 'XX'. Please use a valid country code.".into())
    );
    fake.refuse("");

    fake.set(Session::Lapsed);
    isle_network::services::reread();
    until(&mut svc, "the lapse", |s| {
        matches!(proton(&s).account, Account::Lapsed(_))
    })
    .await;

    proton::sign_out().await.unwrap();
    let s = until(&mut svc, "signed out", |s| {
        proton(&s).account == Account::SignedOut
    })
    .await;
    assert!(proton(&s).countries.is_empty() && proton(&s).settings.is_empty());

    let calls = fake.calls();
    assert!(calls.contains(&"connect --city Zürich".to_owned()));
    assert!(calls.contains(&"cities list CH".to_owned()));

    let _ = std::fs::remove_dir_all(&dir);
    let _ = Command::new("kill").arg(pid.to_string()).status();
}

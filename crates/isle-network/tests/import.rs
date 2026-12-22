//! A WireGuard file imported against a fake NetworkManager on a private system bus: added
//! off and not joining by itself, listed as a VPN; a long name and a bad key refused.

use std::process::Command;

use isle_fakes::network::NetworkManager;
use zbus::zvariant::{OwnedValue, Value};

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

const FILE: &str = "[Interface]\nPrivateKey = yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=\n\
Address = 10.2.0.2/32\nDNS = 10.2.0.1\n\n[Peer]\n\
PublicKey = xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=\nAllowedIPs = 0.0.0.0/0\n\
Endpoint = 203.0.113.4:51820\n";

#[tokio::test(flavor = "multi_thread")]
async fn a_wireguard_file_is_added_off_and_a_bad_one_refused_in_words() {
    let (address, pid) = private_bus();
    // One test in this binary, before any connection: the variable is set once.
    unsafe { std::env::set_var("DBUS_SYSTEM_BUS_ADDRESS", &address) };
    let nm = NetworkManager::start(&address, Vec::new(), Vec::new())
        .await
        .unwrap();
    let dir = std::env::temp_dir().join(format!("isle-import-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();

    let travel = dir.join("travel.conf");
    std::fs::write(&travel, FILE).unwrap();
    let name = isle_network::import::import(&travel).await.unwrap();
    assert_eq!(name, "travel");
    let added = nm.added();
    let (_, flags, settings) = &added[0];
    assert_eq!(flags & 0x1, 0x1, "saved to disk");
    let owned = |v: Value<'_>| OwnedValue::try_from(v).unwrap();
    assert_eq!(
        settings["connection"]["autoconnect"],
        owned(Value::from(false))
    );
    assert_eq!(
        settings["connection"]["interface-name"],
        owned(Value::from("travel"))
    );
    assert!(settings["wireguard"].contains_key("peers"));

    let (publisher, mut rx) = isle_bus::snapshot::<isle_network::State>();
    tokio::spawn(isle_network::watch(publisher));
    let vpn = loop {
        rx.changed().await.unwrap();
        let snapshot = rx.borrow().clone();
        if let Some(v) = snapshot.state.vpns.iter().find(|v| v.name == "travel") {
            break v.clone();
        }
    };
    assert_eq!(vpn.kind, "WireGuard");
    assert_eq!(vpn.link, isle_network::Link::Disconnected);

    let long = dir.join("my-travel-tunnel.conf");
    std::fs::write(&long, FILE).unwrap();
    let refused = isle_network::import::import(&long).await.unwrap_err();
    assert_eq!(refused.file, "my-travel-tunnel.conf");
    assert!(
        refused.why.contains("at most 15 letters"),
        "{}",
        refused.why
    );

    let bad = dir.join("bad.conf");
    std::fs::write(&bad, "[Interface]\nPrivateKey = nope\n").unwrap();
    let refused = isle_network::import::import(&bad).await.unwrap_err();
    assert_eq!(refused.why, "Its private key isn't a WireGuard key.");
    assert_eq!(nm.added().len(), 1, "nothing added for a refusal");

    let _ = std::fs::remove_dir_all(&dir);
    let _ = Command::new("kill").arg(pid.to_string()).status();
}

//! The keyring source against a fake Secret Service: logins and Wi-Fi listed without a
//! secret, app secrets left out, one field fetched, and a locked default collection.

use isle_fakes::secrets::{CollectionSpec, ItemSpec, SecretService};
use isle_vault::{EntryKind, Error, Field, Source, State, keyring::Keyring};

fn login() -> CollectionSpec {
    CollectionSpec {
        id: "login".into(),
        label: "Login".into(),
        locked: false,
        alias: Some("default".into()),
        items: vec![
            ItemSpec::new(
                "Harbour",
                "org.gnome.keyring.NetworkPassword",
                &[("user", "alex@studio.example"), ("server", "harbour.example")],
                "fake-secret-harbour",
            ),
            ItemSpec::new(
                "Network secret for Home/802-11-wireless-security/psk",
                "org.freedesktop.NetworkManager.Connection",
                &[
                    ("connection-uuid", "u-home"),
                    ("setting-name", "802-11-wireless-security"),
                    ("setting-key", "psk"),
                ],
                "fake-secret-wifi",
            ),
            ItemSpec::new(
                "Chromium Safe Storage",
                "chrome_libsecret_os_crypt_password_v2",
                &[("application", "chromium")],
                "fake-secret-storage",
            ),
        ],
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn logins_and_wifi_are_listed_and_one_field_is_fetched() {
    let bus = isle_fakes::Bus::start();
    let fake = SecretService::start(&bus.address, vec![login()]).await.unwrap();
    let conn = isle_fakes::connect(&bus.address).await.unwrap();
    let keyring = Keyring::open(conn).await.unwrap();

    assert_eq!(keyring.state().await, State::Ready);
    let entries = keyring.list().await.unwrap();
    assert_eq!(fake.fetched(), 0, "listing reads no secret");
    let titles: Vec<(&str, EntryKind)> = entries.iter().map(|e| (e.title.as_str(), e.kind)).collect();
    assert_eq!(
        titles,
        [
            ("Harbour", EntryKind::Login),
            ("Network secret for Home/802-11-wireless-security/psk", EntryKind::WiFi)
        ]
    );
    let harbour = &entries[0];
    assert_eq!(harbour.user.as_deref(), Some("alex@studio.example"));
    assert_eq!(harbour.websites, ["harbour.example"]);
    assert_eq!(harbour.vault, "Login");

    let user = keyring.fetch(&harbour.id.key, Field::User).await.unwrap();
    assert_eq!(&*user, "alex@studio.example");
    assert_eq!(fake.fetched(), 0, "the user name is not a secret");
    let password = keyring.fetch(&harbour.id.key, Field::Password).await.unwrap();
    assert_eq!(&*password, "fake-secret-harbour");
    assert_eq!(fake.fetched(), 1);
    assert_eq!(
        keyring.fetch("/org/freedesktop/secrets/collection/login/99", Field::Password).await,
        Err(Error::Missing).map(|_: ()| unreachable!())
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_locked_default_collection_is_locked_and_lists_nothing() {
    let bus = isle_fakes::Bus::start();
    let mut c = login();
    c.locked = true;
    let _fake = SecretService::start(&bus.address, vec![c]).await.unwrap();
    let conn = isle_fakes::connect(&bus.address).await.unwrap();
    let keyring = Keyring::open(conn).await.unwrap();
    assert_eq!(keyring.state().await, State::Locked);
    assert!(keyring.list().await.unwrap().is_empty());
}

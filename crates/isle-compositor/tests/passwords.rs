//! Spotlight's Passwords scope against a fake keyring and polkit: `*` lists and copies,
//! ⌘\ types into the window in front, and a password the layout can't type is refused.
//! Needs `--features test-hooks`.
#![cfg(feature = "test-hooks")]

mod common;

use common::{Isle, keys::*, wait_until};
use isle_fakes::{
    polkit::{Answer, Polkit},
    secrets::{CollectionSpec, ItemSpec, SecretService},
};

const SPACE: u32 = 57;
const RETURN: u32 = 28;
const TAB: u32 = 15;
const EIGHT: u32 = 9;
const BACKSLASH: u32 = 43;
const G: u32 = 34;
const I: u32 = 23;
const T: u32 = 20;
const P: u32 = 25;
const APP: &str = "com.discordapp.Discord";

fn keyring(discord: &str) -> Vec<CollectionSpec> {
    vec![CollectionSpec {
        id: "login".into(),
        label: "Login".into(),
        locked: false,
        alias: Some("default".into()),
        items: vec![
            ItemSpec::new(
                "Discord",
                "org.gnome.keyring.NetworkPassword",
                &[("user", "alexp"), ("server", "discord.com")],
                discord,
            ),
            ItemSpec::new(
                "GitHub",
                "org.gnome.keyring.NetworkPassword",
                &[("user", "alexparlett"), ("server", "github.com")],
                "fake-secret-github",
            ),
        ],
    }]
}

async fn status(isle: &Isle) -> serde_json::Value {
    serde_json::from_str(&isle.test().await.spotlight().await.unwrap()).unwrap()
}

/// The scope's lines as text: `# header` or a row's title.
async fn lines(isle: &Isle) -> Vec<String> {
    status(isle).await["lines"]
        .as_array()
        .map(|l| {
            l.iter()
                .map(|l| match l["header"].as_str() {
                    Some(h) => format!("# {h}"),
                    None => l["title"].as_str().unwrap_or("").to_owned(),
                })
                .collect()
        })
        .unwrap_or_default()
}

async fn start(
    name: &str,
    app: &str,
    discord: &str,
) -> (Isle, common::Client, SecretService, Polkit) {
    let mut isle = Isle::start(name).await;
    let secrets = SecretService::start(&isle.bus_address(), keyring(discord))
        .await
        .unwrap();
    let polkit = Polkit::start(&isle.system_address()).await.unwrap();
    polkit.answer(Answer::Allow);
    let client = isle.client(app, "3366ff");
    client.wait_for("keyboard-enter").await;
    (isle, client, secrets, polkit)
}

/// The client pastes until it gets `text`, as the copy lands after the fetch.
async fn pasted(client: &common::Client, text: &str) {
    client.clear();
    wait_until(|| async {
        client.send("paste");
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        client.printed(&format!("pasted {text}"))
    })
    .await;
}

/// ⌘\ over the window in front, waiting for its rows.
async fn fill(isle: &Isle) {
    isle.chord(&[SUPER, BACKSLASH]).await;
    wait_until(|| async { lines(isle).await.iter().any(|l| l == "Discord") }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn star_lists_the_keyring_and_return_copies_the_password_out_of_history() {
    let (isle, client, secrets, polkit) =
        start("passwords-copy", "isle.test.Editor", "fake-secret-discord").await;
    isle.chord(&[SUPER, SPACE]).await;
    wait_until(|| async { status(&isle).await["open"] == true }).await;
    isle.chord(&[SHIFT, EIGHT]).await;
    wait_until(|| async { status(&isle).await["scope"] == "Passwords" }).await;
    wait_until(|| async { lines(&isle).await == ["# Login keyring", "Discord", "GitHub"] }).await;
    let hints = status(&isle).await["hints"].clone();
    assert_eq!(hints[0][1], "Copy password", "{hints}");
    assert_eq!(secrets.fetched(), 0, "nothing is fetched to list");

    for key in [G, I, T] {
        isle.chord(&[key]).await;
    }
    wait_until(|| async { lines(&isle).await == ["# Login keyring", "GitHub"] }).await;
    isle.chord(&[RETURN]).await;
    wait_until(|| async { status(&isle).await["open"] == false }).await;
    wait_until(|| async { secrets.fetched() == 1 }).await;
    pasted(&client, "fake-secret-github").await;
    assert_eq!(polkit.checks().len(), 1);
    let index = isle.dir.join("state/isle/clipboard/index.json");
    assert!(
        !std::fs::read_to_string(&index)
            .unwrap_or_default()
            .contains("fake-secret")
    );

    // Shift+Return copies the user name, ungated.
    isle.chord(&[SUPER, SPACE]).await;
    isle.chord(&[SHIFT, EIGHT]).await;
    for key in [G, I, T] {
        isle.chord(&[key]).await;
    }
    wait_until(|| async { lines(&isle).await == ["# Login keyring", "GitHub"] }).await;
    isle.chord(&[SHIFT, RETURN]).await;
    wait_until(|| async { status(&isle).await["open"] == false }).await;
    pasted(&client, "alexparlett").await;
    assert_eq!(polkit.checks().len(), 1);
    assert!(!isle.log().contains("fake-secret"), "no secret in the log");
}

#[tokio::test(flavor = "multi_thread")]
async fn cmd_backslash_puts_the_apps_logins_first_and_types_into_its_window() {
    let (isle, client, _secrets, polkit) =
        start("passwords-fill", APP, "fake-secret-discord").await;
    fill(&isle).await;
    let shown = lines(&isle).await;
    assert!(shown[0].starts_with("# For "), "{shown:?}");
    assert_eq!(shown[1], "Discord");
    assert_eq!(
        shown[2..],
        ["# Login keyring".to_owned(), "GitHub".to_owned()]
    );
    assert_eq!(status(&isle).await["hints"][0][1], "User name and password");

    client.clear();
    isle.chord(&[RETURN]).await;
    // `alexp`, Tab, then the password's first letter.
    client.wait_for(&format!("key {TAB} pressed")).await;
    client.wait_for(&format!("key {F} pressed")).await;
    let pressed = client.lines_with("pressed");
    let tab = pressed
        .iter()
        .position(|l| *l == format!("key {TAB} pressed"))
        .unwrap();
    assert!(
        pressed[..tab]
            .iter()
            .any(|l| *l == format!("key {P} pressed")),
        "{pressed:?}"
    );
    assert_eq!(polkit.checks().len(), 1);

    // Option+Return types the password alone.
    fill(&isle).await;
    client.clear();
    isle.chord(&[ALT, RETURN]).await;
    client.wait_for(&format!("key {F} pressed")).await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(
        !client.printed(&format!("key {TAB} pressed")),
        "no user name, no Tab"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_password_the_layout_cannot_type_is_refused_whole() {
    let (isle, client, _secrets, _polkit) = start("passwords-refused", APP, "pässword").await;
    fill(&isle).await;
    client.clear();
    isle.chord(&[ALT, RETURN]).await;
    wait_until(|| async {
        isle.test()
            .await
            .banners()
            .await
            .unwrap()
            .contains("Nothing was typed")
    })
    .await;
    assert!(
        !client.printed(&format!("key {P} pressed")),
        "nothing is typed"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cmd_backslash_types_into_an_x11_window() {
    let mut isle = Isle::start("passwords-x11").await;
    let _secrets = SecretService::start(&isle.bus_address(), keyring("fake-secret-discord"))
        .await
        .unwrap();
    let polkit = Polkit::start(&isle.system_address()).await.unwrap();
    polkit.answer(Answer::Allow);
    let client = isle
        .x11_client(&["--class", "isle.test.X11", "--colour", "ff0000"])
        .await;
    client.wait_for("focus-in").await;
    fill(&isle).await;
    client.clear();
    isle.chord(&[RETURN]).await;
    // X11 keycodes are evdev's plus 8: `alexp`, Tab, then the password's `f`.
    client.wait_for(&format!("key {} pressed", TAB + 8)).await;
    client.wait_for(&format!("key {} pressed", F + 8)).await;
    let pressed = client.lines_with("pressed");
    let tab = pressed
        .iter()
        .position(|l| *l == format!("key {} pressed", TAB + 8))
        .unwrap();
    assert!(
        pressed[..tab]
            .iter()
            .any(|l| *l == format!("key {} pressed", P + 8)),
        "{pressed:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn cmd_backslash_acts_over_a_game() {
    let (isle, client, _secrets, _polkit) =
        start("passwords-game", "steam_app_1", "fake-secret-discord").await;
    let id = isle.wait_for_window("steam_app_1").await.id;
    wait_until(|| async { isle.window(id).await.game }).await;
    fill(&isle).await;
    client.clear();
    isle.chord(&[ALT, RETURN]).await;
    client.wait_for(&format!("key {F} pressed")).await;
}

/// Files under `root` holding `needle`.
fn files_holding(root: &std::path::Path, needle: &[u8]) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    let mut dirs = vec![root.to_owned()];
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
            } else if std::fs::read(&path)
                .is_ok_and(|b| b.windows(needle.len()).any(|w| w == needle))
            {
                found.push(path);
            }
        }
    }
    found
}

#[tokio::test(flavor = "multi_thread")]
async fn the_canary_leaves_no_trace_after_a_fill_and_a_copy() {
    const CANARY: &str = "canaryfillsecret";
    let (isle, client, secrets, _polkit) = start("passwords-canary", APP, CANARY).await;
    fill(&isle).await;
    client.clear();
    isle.chord(&[RETURN]).await;
    client.wait_for(&format!("key {TAB} pressed")).await;
    wait_until(|| async { secrets.fetched() == 1 }).await;

    isle.chord(&[SUPER, SPACE]).await;
    isle.chord(&[SHIFT, EIGHT]).await;
    wait_until(|| async { lines(&isle).await.iter().any(|l| l == "Discord") }).await;
    isle.chord(&[RETURN]).await;
    pasted(&client, CANARY).await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;

    assert!(!isle.log().contains(CANARY), "the canary is in the log");
    let found = files_holding(&isle.dir, CANARY.as_bytes());
    assert!(found.is_empty(), "the canary is in {found:?}");
}

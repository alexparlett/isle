//! AutoFill on a test client's fields, against a fake keyring and polkit: the icon and list
//! placed at the click that focused the field or under its caret, the gate asked once, the
//! fill committed into the field, the email-then-password offer, the list's keys and a
//! skipped app. Needs
//! `--features test-hooks`.
#![cfg(feature = "test-hooks")]

mod common;

use common::Isle;
use isle_fakes::{
    polkit::{Answer, Polkit},
    secrets::{CollectionSpec, ItemSpec, SecretService},
};

const LEFT: u32 = 0x110;
const ESC: u32 = 1;
const RETURN: u32 = 28;
const DOWN: u32 = 108;
const A: u32 = 30;
const APP: &str = "com.discordapp.Discord";

async fn autofill(isle: &Isle) -> serde_json::Value {
    serde_json::from_str(&isle.test().await.autofill().await.unwrap()).unwrap()
}

fn keyring() -> Vec<CollectionSpec> {
    vec![CollectionSpec {
        id: "login".into(),
        label: "Login".into(),
        locked: false,
        alias: Some("default".into()),
        items: vec![
            ItemSpec::new(
                "Discord",
                "org.gnome.keyring.NetworkPassword",
                &[("user", "alex@studio.example"), ("server", "discord.com")],
                "fake-secret-discord",
            ),
            ItemSpec::new(
                "Discord (old)",
                "org.gnome.keyring.NetworkPassword",
                &[("user", "alex.p"), ("server", "https://discord.com/login")],
                "fake-secret-old",
            ),
            ItemSpec::new(
                "GitHub",
                "org.gnome.keyring.NetworkPassword",
                &[("user", "alexp"), ("server", "github.com")],
                "fake-secret-github",
            ),
        ],
    }]
}

/// Waits until AutoFill's state passes `check`, showing the state when it never does.
async fn until(isle: &Isle, check: impl Fn(&serde_json::Value) -> bool) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let state = autofill(isle).await;
        if check(&state) {
            return;
        }
        assert!(std::time::Instant::now() < deadline, "AutoFill never got there: {state}\n{}", isle.log());
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

async fn click(isle: &Isle, at: (f64, f64)) {
    let test = isle.test().await;
    test.pointer_to(at.0, at.1).await.unwrap();
    test.button(LEFT, true).await.unwrap();
    test.button(LEFT, false).await.unwrap();
}

/// Starts Isle with the fakes and a client of `app` holding a `field`, then focuses it by a
/// click from another window, as a sign-in field is focused.
async fn setup(name: &str, app: &str, field: &str) -> (Isle, common::Client, SecretService, Polkit) {
    let mut isle = Isle::start(name).await;
    let secrets = SecretService::start(&isle.bus_address(), keyring()).await.unwrap();
    let polkit = Polkit::start(&isle.system_address()).await.unwrap();
    polkit.answer(Answer::Allow);
    let client = isle.client(app, "3366ff");
    client.wait_for("keyboard-enter").await;
    client.send(&format!("text-field {field}"));
    let w = isle.wait_for_window(app).await;
    // Small and centred, so the click lands beside it on the field's window.
    let other = isle.client_with(&["--app-id", "isle.test.Other", "--size", "100x80"]);
    other.wait_for("keyboard-enter").await;
    client.clear();
    click(&isle, ((w.x + 40) as f64, (w.y + 40) as f64)).await;
    client.wait_for("text-input enter").await;
    std::mem::forget(other);
    (isle, client, secrets, polkit)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_password_field_offers_the_apps_logins_and_a_choice_fills_it() {
    let (isle, client, secrets, polkit) = setup("autofill-fill", APP, "password").await;
    until(&isle, |s| s["open"]["entries"].as_array().is_some_and(|e| e.len() == 2)).await;
    let state = autofill(&isle).await;
    assert_eq!(state["open"]["kind"], "Password");
    assert_eq!(state["open"]["entries"], serde_json::json!(["Discord", "Discord (old)"]));
    assert!(state["open"]["placed"]["click"].is_array(), "placed at the click: {state}");
    assert_eq!(state["open"]["list_open"], true);
    assert_eq!(state["shown"], true);
    assert_eq!(secrets.fetched(), 0, "nothing is fetched to offer");

    // Return fills with the first; the gate is asked once.
    isle.chord(&[RETURN]).await;
    client.wait_for("text-input commit fake-secret-discord").await;
    assert!(!client.printed("key 28 pressed"), "Return was the list's");
    assert_eq!(secrets.fetched(), 1);
    let checks = polkit.checks();
    assert_eq!(checks.len(), 1);
    assert_eq!(checks[0].action, "io.github.alexparlett.Isle.Keychain.reveal");
    let state = autofill(&isle).await;
    assert_eq!(state["open"]["list_open"], false, "the icon stays, the list closes");
    assert_eq!(state["shown"], true);

    // The icon opens the list again; ↓ and a click on the second row fills it, ungated now.
    let icon = state["open"]["icon"].as_array().unwrap().clone();
    let icon = (icon[0].as_f64().unwrap() + 12.0, icon[1].as_f64().unwrap() + 12.0);
    click(&isle, icon).await;
    until(&isle, |s| s["open"]["list_open"] == true).await;
    isle.chord(&[DOWN]).await;
    until(&isle, |s| s["open"]["selected"] == 1).await;
    isle.chord(&[RETURN]).await;
    client.wait_for("text-input commit fake-secret-old").await;
    assert_eq!(polkit.checks().len(), 1, "the grant holds");
    assert!(!isle.log().contains("fake-secret"), "no secret in the log");
}

#[tokio::test(flavor = "multi_thread")]
async fn escape_and_a_typed_key_close_the_list_and_a_resend_does_not_reopen_it() {
    let (isle, client, _secrets, _polkit) = setup("autofill-keys", APP, "password").await;
    until(&isle, |s| s["open"]["list_open"] == true).await;
    isle.chord(&[ESC]).await;
    until(&isle, |s| s["open"]["list_open"] == false).await;
    assert!(!client.printed("key 1 pressed"), "Escape was the list's");
    // The field says it is a password again after a key, as GTK and Electron do.
    client.send("text-field-switch password");
    client.wait_for("text-input switched").await;
    assert_eq!(autofill(&isle).await["open"]["list_open"], false);

    let icon = autofill(&isle).await["open"]["icon"].as_array().unwrap().clone();
    click(&isle, (icon[0].as_f64().unwrap() + 12.0, icon[1].as_f64().unwrap() + 12.0)).await;
    until(&isle, |s| s["open"]["list_open"] == true).await;
    client.clear();
    isle.chord(&[A]).await;
    client.wait_for("key 30 released").await;
    assert_eq!(autofill(&isle).await["open"]["list_open"], false, "a typed key closes it");
    assert!(client.printed("key 30 pressed"), "and reaches the field");
    let state = autofill(&isle).await;
    assert!(state["open"]["placed"].is_null() && state["shown"] == false, "at a click the icon goes: {state}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_email_fill_offers_its_entry_first_on_the_password() {
    let (isle, client, secrets, polkit) = setup("autofill-email", APP, "email").await;
    until(&isle, |s| s["open"]["kind"] == "Email").await;
    isle.chord(&[DOWN]).await;
    isle.chord(&[RETURN]).await;
    client.wait_for("text-input commit alex.p").await;
    assert_eq!(secrets.fetched(), 0, "a user name is not a secret");
    assert!(polkit.checks().is_empty(), "nor gated");
    client.send("text-field-switch password");
    client.wait_for("text-input switched").await;
    until(&isle, |s| s["open"]["kind"] == "Password").await;
    let state = autofill(&isle).await;
    assert_eq!(state["open"]["entries"][0], "Discord (old)");
    assert_eq!(state["open"]["just_used"], "Discord (old)");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_browser_and_a_plain_field_get_nothing() {
    let (isle, _client, _secrets, _polkit) = setup("autofill-skip", "firefox", "password").await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let state = autofill(&isle).await;
    assert!(state["open"].is_null(), "a browser is skipped: {state}");
    assert_eq!(state["shown"], false);

    let (isle, _client, _secrets, _polkit) = setup("autofill-plain", APP, "normal").await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(autofill(&isle).await["open"].is_null(), "a plain field is not a sign-in's");
}

#[tokio::test(flavor = "multi_thread")]
async fn focus_leaving_the_field_takes_the_icon_and_list_and_returning_brings_the_icon_back() {
    let (mut isle, client, _secrets, _polkit) = setup("autofill-leave", APP, "password").await;
    until(&isle, |s| s["shown"] == true).await;
    let other = isle.wait_for_window("isle.test.Other").await;
    assert!(isle.windows_proxy().await.focus(other.id).await.unwrap());
    client.wait_for("text-input leave").await;
    until(&isle, |s| s["shown"] == false && s["open"].is_null()).await;

    // Back with no click, as from the gate's prompt: the icon where it was, the list closed.
    let field = isle.wait_for_window(APP).await;
    tokio::time::sleep(std::time::Duration::from_millis(1600)).await;
    assert!(isle.windows_proxy().await.focus(field.id).await.unwrap());
    until(&isle, |s| s["shown"] == true && s["open"]["list_open"] == false).await;
    assert!(autofill(&isle).await["open"]["placed"]["click"].is_array());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_field_reached_without_a_click_hangs_its_list_under_the_caret() {
    let mut isle = Isle::start("autofill-caret").await;
    let _secrets = SecretService::start(&isle.bus_address(), keyring()).await.unwrap();
    let client = isle.client(APP, "3366ff");
    client.wait_for("keyboard-enter").await;
    let w = isle.wait_for_window(APP).await;
    let other = isle.client_with(&["--app-id", "isle.test.Other", "--size", "100x80"]);
    other.wait_for("keyboard-enter").await;
    client.send("text-field password caret");
    tokio::time::sleep(std::time::Duration::from_millis(1600)).await;
    assert!(isle.windows_proxy().await.focus(w.id).await.unwrap());
    client.wait_for("text-input enter").await;
    until(&isle, |s| s["shown"] == true).await;
    let state = autofill(&isle).await;
    assert_eq!(state["open"]["placed"]["caret"], serde_json::json!([30, 50, 2, 18]), "{state}");
    assert_eq!(state["open"]["list_open"], true);
    let list = state["open"]["list"].as_array().unwrap();
    let (x, y) = (list[0].as_f64().unwrap(), list[1].as_f64().unwrap());
    let below = y - (w.y + 68) as f64;
    assert!((0.0..=8.0).contains(&below), "the list hangs under the caret: {state}");
    assert!(x >= w.x as f64 && x <= (w.x + 30) as f64, "{state}");
    let icon = state["open"]["icon"].as_array().unwrap();
    let middle = icon[1].as_f64().unwrap() + 12.0;
    assert!((middle - (w.y + 59) as f64).abs() < 1.0, "the icon is on the caret's line: {state}");

    // Typing takes the icon away, and the caret the field sends after the key leaves it away.
    isle.chord(&[A]).await;
    client.wait_for("key 30 released").await;
    client.send("text-field-switch password");
    client.wait_for("text-input switched").await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let state = autofill(&isle).await;
    assert!(state["open"]["placed"].is_null() && state["shown"] == false, "{state}");
    drop(other);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_fill_behind_the_gates_prompt_lands_when_the_field_takes_focus_back() {
    use isle_fakes::polkit::Helper;
    let mut isle = Isle::start_env(
        "autofill-gate-prompt",
        "",
        |_| {},
        |dir| {
            vec![
                ("ISLE_POLKIT_SOCKET".into(), dir.join("helper.socket").display().to_string()),
                ("XDG_SESSION_ID".into(), "c7".into()),
            ]
        },
    )
    .await;
    let _helper = Helper::start(&isle.dir.join("helper.socket"), "isle").unwrap();
    let _secrets = SecretService::start(&isle.bus_address(), keyring()).await.unwrap();
    let polkit = Polkit::start(&isle.system_address()).await.unwrap();
    common::wait_until(|| async { polkit.registered().as_deref() == Some("c7") }).await;
    polkit.answer(Answer::AskAgent);
    let client = isle.client(APP, "3366ff");
    client.wait_for("keyboard-enter").await;
    client.send("text-field password");
    let w = isle.wait_for_window(APP).await;
    let other = isle.client_with(&["--app-id", "isle.test.Other", "--size", "100x80"]);
    other.wait_for("keyboard-enter").await;
    client.clear();
    click(&isle, ((w.x + 40) as f64, (w.y + 40) as f64)).await;
    client.wait_for("text-input enter").await;
    until(&isle, |s| s["open"]["list_open"] == true).await;

    isle.chord(&[RETURN]).await;
    client.wait_for("text-input leave").await;
    // The prompt has focus: `isle` and Return.
    common::wait_until(|| async {
        serde_json::from_str::<serde_json::Value>(&isle.test().await.prompts().await.unwrap()).unwrap()["armed"] == true
    })
    .await;
    for key in [23, 31, 38, 18, RETURN] {
        isle.chord(&[key]).await;
    }
    client.wait_for("text-input commit fake-secret-discord").await;
    until(&isle, |s| s["shown"] == true && s["open"]["list_open"] == false).await;
}

/// Choice 18's bars on a release build:
/// `cargo test --release -p isle-compositor --features test-hooks --test autofill -- --ignored bars --nocapture`.
#[tokio::test(flavor = "multi_thread")]
#[ignore]
async fn bars() {
    use std::time::{Duration, Instant};
    let (mut isle, client, _secrets, _polkit) = setup("autofill-bars", APP, "password").await;
    until(&isle, |s| s["open"]["list_open"] == true).await;
    let field = isle.wait_for_window(APP).await;
    let other = isle.wait_for_window("isle.test.Other").await;
    let windows = isle.windows_proxy().await;
    let draws = || async {
        isle_ipc::shell::ShellProxy::new(&isle.bus)
            .await
            .unwrap()
            .list()
            .await
            .unwrap()
            .into_iter()
            .find(|s| s.name == "autofill" && s.open)
            .map_or(0, |s| s.draws)
    };

    // The list in memory: the click that focuses the field to the icon's first frame.
    let mut shown = Vec::new();
    for _ in 0..5 {
        assert!(windows.focus(other.id).await.unwrap());
        until(&isle, |s| s["shown"] == false).await;
        let before = draws().await;
        client.clear();
        let sent = Instant::now();
        click(&isle, ((field.x + 40) as f64, (field.y + 40) as f64)).await;
        // Closed, the surface counts nothing; shown again, its count may start again.
        assert_eq!(before, 0);
        while draws().await == 0 {
            if sent.elapsed() > Duration::from_secs(2) {
                panic!(
                    "never drawn: {} {:?} draws {}",
                    autofill(&isle).await,
                    client.lines_with("text-input"),
                    draws().await
                );
            }
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        shown.push(sent.elapsed().as_secs_f64() * 1000.0);
    }
    println!("focus to the icon's frame, ms: {shown:.1?}");

    // A keyring fill: Return to the field's commit.
    until(&isle, |s| s["open"]["list_open"] == true).await;
    client.clear();
    let sent = Instant::now();
    isle.chord(&[RETURN]).await;
    client.wait_for("text-input commit fake-secret-discord").await;
    let fill = sent.elapsed().as_secs_f64() * 1000.0;
    println!("Return to the commit, ms: {fill:.1}");

    // A key with text-input-v3 on, against one in a plain client.
    async fn typed(isle: &Isle, client: &common::Client) -> Vec<f64> {
        let mut out = Vec::new();
        for _ in 0..20 {
            client.clear();
            let sent = Instant::now();
            isle.chord(&[A]).await;
            client.wait_for("key 30 pressed").await;
            out.push(sent.elapsed().as_secs_f64() * 1000.0);
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        out.sort_by(f64::total_cmp);
        out
    }
    let with_ime = typed(&isle, &client).await;
    let plain = isle.client_with(&["--app-id", "isle.test.Plain", "--size", "300x200"]);
    plain.wait_for("keyboard-enter").await;
    let without = typed(&isle, &plain).await;
    let p95 = |v: &[f64]| v[v.len() * 95 / 100];
    println!("a key, ms, p95: text-input {:.1}, plain {:.1}", p95(&with_ime), p95(&without));

    assert!(shown.iter().all(|&ms| ms < 50.0), "the icon on the next frame: {shown:?}");
    assert!(fill < 500.0, "a fill in half a second: {fill}");
    assert!(p95(&with_ime) < p95(&without) + 5.0, "no key waits on Isle");
}

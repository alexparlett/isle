//! Game Mode holding apps back: listed apps' scopes frozen or slowed down once a game has been
//! in front for the delay, never a game's or the focused app's, released when the game leaves
//! the front, and a record a crash left replayed at start (`p12b-game-mode-apps.md` choice 18);
//! a frozen app sent nothing and its tray item not asked (choices 12, 12a). A directory stands
//! in for `app.slice`; the fake systemd takes the calls, and SIGSTOP freezes. Needs
//! `--features test-hooks`.
#![cfg(feature = "test-hooks")]

mod common;

use std::{
    path::Path,
    time::{Duration, Instant},
};

use common::{Isle, wait_until};
use isle_fakes::systemd::{Systemd, UNSET};
use isle_ipc::settings::SettingsProxy;

/// A scope under the stand-in `app.slice` holding `pids`.
fn scope(dir: &Path, unit: &str, pids: &[i32]) -> std::path::PathBuf {
    let at = dir.join("app.slice").join(unit);
    std::fs::create_dir_all(&at).unwrap();
    let procs: String = pids.iter().map(|p| format!("{p}\n")).collect();
    std::fs::write(at.join("cgroup.procs"), procs).unwrap();
    at
}

async fn start(name: &str) -> Isle {
    Isle::start_env(
        name,
        "",
        |dir| std::fs::create_dir_all(dir.join("app.slice")).unwrap(),
        |dir| {
            vec![(
                "ISLE_APP_SLICE".into(),
                dir.join("app.slice").display().to_string(),
            )]
        },
    )
    .await
}

async fn set(isle: &Isle, key: &str, apps: &[&str]) {
    SettingsProxy::new(&isle.bus)
        .await
        .unwrap()
        .set(key, &zvariant::Value::from(apps.to_vec()))
        .await
        .unwrap();
}

async fn game_window(isle: &Isle, app: &str) -> u64 {
    let id = isle.wait_for_window(app).await.id;
    wait_until(|| async { isle.window(id).await.game }).await;
    id
}

fn record(isle: &Isle) -> serde_json::Value {
    let text = std::fs::read_to_string(isle.dir.join("state/isle/held.json")).unwrap_or_default();
    serde_json::from_str::<serde_json::Value>(&text)
        .map(|v| v["data"].clone())
        .unwrap_or(serde_json::Value::Null)
}

/// A process stopped as a frozen cgroup's are, continued when dropped.
struct Stopped(i32);

impl Stopped {
    fn new(pid: i32) -> Self {
        signal(pid, "-STOP");
        Self(pid)
    }
}

impl Drop for Stopped {
    fn drop(&mut self) {
        signal(self.0, "-CONT");
    }
}

fn signal(pid: i32, which: &str) {
    std::process::Command::new("kill")
        .args([which, &pid.to_string()])
        .status()
        .unwrap();
}

/// The bytes waiting unread on `pid`'s sockets.
fn unread(pid: i32) -> u64 {
    let out = std::process::Command::new("ss")
        .args(["-xpn"])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter(|l| l.contains(&format!("pid={pid},")))
        .filter_map(|l| l.split_whitespace().nth(2)?.parse::<u64>().ok())
        .sum()
}

/// A tray item's `attention`, by its id; `None` while it is not shown.
async fn attention(isle: &Isle, id: &str) -> Option<bool> {
    isle.services().await["tray"]["state"]["items"]
        .as_array()?
        .iter()
        .find(|i| i["id"] == id)
        .and_then(|i| i["attention"].as_bool())
}

const ISLE_SCOPE: &str = "app-isle-chromium-1.scope";
const OWN_SCOPE: &str = "app-org.chromium.Chromium-2.scope";

#[tokio::test(flavor = "multi_thread")]
async fn a_paused_app_is_frozen_behind_a_game_and_thawed_when_it_leaves() {
    let mut isle = start("hold-pause").await;
    let systemd = Systemd::start(&isle.bus_address()).await.unwrap();
    let browser = isle.client("chromium", "3366ff");
    browser.wait_for("keyboard-enter").await;
    let browser_id = isle.wait_for_window("chromium").await.id;
    // Chromium's main process moves into a scope of its own beside Isle's.
    let a = scope(&isle.dir, ISLE_SCOPE, &[browser.pid()]);
    let b = scope(&isle.dir, OWN_SCOPE, &[browser.pid()]);
    systemd.add_scope(ISLE_SCOPE, Some(a)).await.unwrap();
    systemd.add_scope(OWN_SCOPE, Some(b)).await.unwrap();
    set(&isle, "focus.game-mode-pause", &["chromium"]).await;

    let game = isle.client("steam_app_1", "cc3333");
    game.wait_for("keyboard-enter").await;
    game_window(&isle, "steam_app_1").await;
    // Not before the delay, so a Cmd+Tab out and back holds nothing.
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    assert!(systemd.calls().is_empty(), "{:?}", systemd.calls());

    wait_until(|| async { systemd.frozen(ISLE_SCOPE) && systemd.frozen(OWN_SCOPE) }).await;
    let held = record(&isle);
    assert_eq!(held.as_array().map(Vec::len), Some(2), "{held}");
    assert!(
        held.as_array()
            .unwrap()
            .iter()
            .all(|h| h["frozen"] == true && h["app"] == "chromium")
    );

    // Switching to the paused app releases it.
    isle.windows_proxy().await.focus(browser_id).await.unwrap();
    wait_until(|| async { !systemd.frozen(ISLE_SCOPE) && !systemd.frozen(OWN_SCOPE) }).await;
    wait_until(|| async { record(&isle).as_array().is_some_and(Vec::is_empty) }).await;
    let calls = systemd.calls();
    assert_eq!(
        calls.iter().filter(|c| c.starts_with("thaw")).count(),
        2,
        "{calls:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_slowed_app_gets_the_idle_weight_and_its_own_back() {
    let mut isle = start("hold-slow").await;
    let systemd = Systemd::start(&isle.bus_address()).await.unwrap();
    let chat = isle.client("discord", "6677ff");
    chat.wait_for("keyboard-enter").await;
    let a = scope(&isle.dir, "app-isle-discord-1.scope", &[chat.pid()]);
    systemd
        .add_scope("app-isle-discord-1.scope", Some(a))
        .await
        .unwrap();
    set(&isle, "focus.game-mode-slow-down", &["discord"]).await;

    let game = isle.client("steam_app_1", "cc3333");
    game.wait_for("keyboard-enter").await;
    let game_id = game_window(&isle, "steam_app_1").await;
    wait_until(|| async { systemd.weight("app-isle-discord-1.scope") == Some(0) }).await;
    assert!(!systemd.frozen("app-isle-discord-1.scope"));
    assert_eq!(record(&isle)[0]["weight"], UNSET);

    // Closing the game leaves no game in front: the weight goes back to not set.
    std::process::Command::new("kill")
        .arg(game.pid().to_string())
        .status()
        .unwrap();
    wait_until(|| async { isle.windows().await.iter().all(|w| w.id != game_id) }).await;
    wait_until(|| async { systemd.weight("app-isle-discord-1.scope") == Some(UNSET) }).await;
    assert!(
        systemd
            .calls()
            .contains(&"weight app-isle-discord-1.scope unset runtime=true".to_owned()),
        "{:?}",
        systemd.calls()
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_game_launchers_scope_and_the_focused_app_are_never_held() {
    let mut isle = start("hold-guards").await;
    let systemd = Systemd::start(&isle.bus_address()).await.unwrap();
    let launcher = isle.client("steam", "224466");
    launcher.wait_for("keyboard-enter").await;
    let notes = isle.client("notes", "eeee66");
    notes.wait_for("keyboard-enter").await;
    // The game runs in its launcher's scope, as a game Steam starts does.
    let game = isle.client("steam_app_1", "cc3333");
    game.wait_for("keyboard-enter").await;
    let steam = scope(
        &isle.dir,
        "app-isle-steam-1.scope",
        &[launcher.pid(), game.pid()],
    );
    let n = scope(&isle.dir, "app-isle-notes-1.scope", &[notes.pid()]);
    systemd
        .add_scope("app-isle-steam-1.scope", Some(steam))
        .await
        .unwrap();
    systemd
        .add_scope("app-isle-notes-1.scope", Some(n))
        .await
        .unwrap();
    set(&isle, "focus.game-mode-pause", &["steam", "notes"]).await;
    game_window(&isle, "steam_app_1").await;

    wait_until(|| async { systemd.frozen("app-isle-notes-1.scope") }).await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert!(
        !systemd.frozen("app-isle-steam-1.scope"),
        "{:?}",
        systemd.calls()
    );
    assert!(
        isle.log().contains("not held: it holds a game or Isle"),
        "the guard says why"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_record_a_crash_left_is_thawed_at_start() {
    const UNIT: &str = "app-isle-firefox-1.scope";
    let isle = Isle::start_env(
        "hold-restore",
        "",
        |dir| {
            std::fs::create_dir_all(dir.join("app.slice")).unwrap();
            std::fs::create_dir_all(dir.join("state/isle")).unwrap();
            std::fs::write(
                dir.join("state/isle/held.json"),
                format!(
                    r#"{{"version":1,"data":[{{"unit":"{UNIT}","app":"firefox","frozen":true,"slowed":true,"weight":{UNSET}}}]}}"#
                ),
            )
            .unwrap();
        },
        |dir| vec![("ISLE_APP_SLICE".into(), dir.join("app.slice").display().to_string())],
    )
    .await;
    let systemd = Systemd::start(&isle.bus_address()).await.unwrap();
    systemd.add_scope(UNIT, None).await.unwrap();
    // The start's try found no systemd; the record stands and the next look releases it.
    let mut isle = isle;
    let other = isle.client("notes", "eeee66");
    other.wait_for("keyboard-enter").await;
    wait_until(|| async {
        let calls = systemd.calls();
        calls.contains(&format!("thaw {UNIT}"))
            && calls.contains(&format!("weight {UNIT} unset runtime=true"))
    })
    .await;
    wait_until(|| async { record(&isle).as_array().is_some_and(Vec::is_empty) }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_paused_app_playing_sound_is_slowed_down_and_frozen_when_it_stops() {
    const UNIT: &str = "app-isle-discord-1.scope";
    let mut isle = start("hold-sound").await;
    if !isle.start_audio().await {
        eprintln!("PipeWire is not installed; skipped");
        return;
    }
    wait_until(|| async { isle.services().await["audio"]["available"] == true }).await;
    let systemd = Systemd::start(&isle.bus_address()).await.unwrap();
    let chat = isle.client("discord", "6677ff");
    chat.wait_for("keyboard-enter").await;
    let call = isle.audio_process(
        "pacat",
        &[
            "--playback",
            "--client-name=Voice",
            "--device=isle-test-speakers",
            "/dev/zero",
        ],
    );
    let call_pid = call.lock().unwrap().id() as i32;
    let a = scope(&isle.dir, UNIT, &[chat.pid(), call_pid]);
    systemd.add_scope(UNIT, Some(a)).await.unwrap();
    wait_until(|| async {
        isle.services().await["audio"]["state"]["playing"]
            .as_array()
            .is_some_and(|p| !p.is_empty())
    })
    .await;
    set(&isle, "focus.game-mode-pause", &["discord"]).await;

    let game = isle.client("steam_app_1", "cc3333");
    game.wait_for("keyboard-enter").await;
    game_window(&isle, "steam_app_1").await;
    wait_until(|| async { systemd.weight(UNIT) == Some(0) }).await;
    assert!(!systemd.frozen(UNIT), "the call keeps it from pausing");

    call.lock().unwrap().kill().unwrap();
    wait_until(|| async { systemd.frozen(UNIT) }).await;
    // Released, it is thawed and its weight put back.
    std::process::Command::new("kill")
        .arg(game.pid().to_string())
        .status()
        .unwrap();
    wait_until(|| async { !systemd.frozen(UNIT) && systemd.weight(UNIT) == Some(UNSET) }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_scope_gone_while_held_leaves_the_record() {
    const UNIT: &str = "app-isle-notes-1.scope";
    let mut isle = start("hold-gone").await;
    let systemd = Systemd::start(&isle.bus_address()).await.unwrap();
    let notes = isle.client("notes", "eeee66");
    notes.wait_for("keyboard-enter").await;
    let notes_id = isle.wait_for_window("notes").await.id;
    let a = scope(&isle.dir, UNIT, &[notes.pid()]);
    systemd.add_scope(UNIT, Some(a)).await.unwrap();
    set(&isle, "focus.game-mode-pause", &["notes"]).await;
    let game = isle.client("steam_app_1", "cc3333");
    game.wait_for("keyboard-enter").await;
    game_window(&isle, "steam_app_1").await;
    wait_until(|| async { systemd.frozen(UNIT) }).await;

    systemd.remove_scope(UNIT).await;
    isle.windows_proxy().await.focus(notes_id).await.unwrap();
    wait_until(|| async { record(&isle).as_array().is_some_and(Vec::is_empty) }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_paused_apps_tray_item_is_not_asked_until_it_is_released() {
    const UNIT: &str = "app-isle-notes-1.scope";
    let mut isle = start("hold-tray").await;
    let systemd = Systemd::start(&isle.bus_address()).await.unwrap();
    let notes = isle.client("notes", "eeee66");
    notes.wait_for("keyboard-enter").await;
    notes.send("tray --id notes");
    notes.wait_for("tray registered").await;
    let chat = isle.client("chat", "6677ff");
    chat.wait_for("keyboard-enter").await;
    chat.send("tray --id chat");
    chat.wait_for("tray registered").await;
    wait_until(|| async {
        attention(&isle, "notes").await.is_some() && attention(&isle, "chat").await.is_some()
    })
    .await;
    let a = scope(&isle.dir, UNIT, &[notes.pid()]);
    systemd.add_scope(UNIT, Some(a)).await.unwrap();
    set(&isle, "focus.game-mode-pause", &["notes"]).await;
    let game = isle.client("steam_app_1", "cc3333");
    game.wait_for("keyboard-enter").await;
    game_window(&isle, "steam_app_1").await;
    wait_until(|| async { systemd.frozen(UNIT) }).await;

    let stopped = Stopped::new(notes.pid());
    // Another item's change is read at once, not after the stopped item's limit.
    let asked = Instant::now();
    chat.send("tray-attention");
    wait_until(|| async { attention(&isle, "chat").await == Some(true) }).await;
    assert!(
        asked.elapsed() < Duration::from_millis(1500),
        "{:?}",
        asked.elapsed()
    );

    // Its own change while held is not read; the item stays as it was.
    notes.send("tray-attention");
    drop(stopped);
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_eq!(attention(&isle, "notes").await, Some(false));

    std::process::Command::new("kill")
        .arg(game.pid().to_string())
        .status()
        .unwrap();
    wait_until(|| async { !systemd.frozen(UNIT) }).await;
    wait_until(|| async { attention(&isle, "notes").await == Some(true) }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tray_item_that_does_not_answer_holds_the_others_back_only_for_the_limit() {
    let mut isle = start("hold-tray-limit").await;
    let silent = isle.client("notes", "eeee66");
    silent.wait_for("keyboard-enter").await;
    silent.send("tray --id silent");
    silent.wait_for("tray registered").await;
    let chat = isle.client("chat", "6677ff");
    chat.wait_for("keyboard-enter").await;
    chat.send("tray --id chat");
    chat.wait_for("tray registered").await;
    wait_until(|| async { attention(&isle, "chat").await.is_some() }).await;

    let _stopped = Stopped::new(silent.pid());
    let asked = Instant::now();
    chat.send("tray-attention");
    while attention(&isle, "chat").await != Some(true) {
        // zbus's own timeout is 25 s.
        assert!(
            asked.elapsed() < Duration::from_secs(4),
            "held back past the limit"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(
        attention(&isle, "silent").await,
        None,
        "dropped until it answers"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn a_frozen_app_behind_a_full_screen_game_is_sent_nothing() {
    const UNIT: &str = "app-isle-notes-1.scope";
    let mut isle = start("hold-quiet").await;
    let systemd = Systemd::start(&isle.bus_address()).await.unwrap();
    let notes = isle.client("notes", "eeee66");
    notes.wait_for("keyboard-enter").await;
    let notes_id = isle.wait_for_window("notes").await.id;
    let a = scope(&isle.dir, UNIT, &[notes.pid()]);
    systemd.add_scope(UNIT, Some(a)).await.unwrap();
    set(&isle, "focus.game-mode-pause", &["notes"]).await;
    let game = isle.client("steam_app_1", "cc3333");
    game.wait_for("keyboard-enter").await;
    let game_id = game_window(&isle, "steam_app_1").await;
    isle_ipc::desktops::DesktopsProxy::new(&isle.bus)
        .await
        .unwrap()
        .set_full_screen(game_id, true)
        .await
        .unwrap();
    wait_until(|| async { systemd.frozen(UNIT) }).await;
    // Whatever the full screen's configure and Space change sent it, it read before stopping.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let stopped = Stopped::new(notes.pid());
    assert_eq!(unread(notes.pid()), 0);

    // The pointer, a copy, a notification and Spotlight, all over the game.
    let test = isle.test().await;
    for i in 0..20 {
        test.pointer_to(100.0 + f64::from(i) * 40.0, 300.0)
            .await
            .unwrap();
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    game.send("copy while frozen");
    game.send("notify summary=Ping body=While_frozen");
    let shell = isle_ipc::shell::ShellProxy::new(&isle.bus).await.unwrap();
    shell.spotlight("open").await.unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    shell.spotlight("close").await.unwrap();
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(unread(notes.pid()), 0, "a frozen app was sent events");

    // Switched to, it is released, thawed, and answers as before.
    drop(stopped);
    notes.clear();
    isle.windows_proxy().await.focus(notes_id).await.unwrap();
    wait_until(|| async { !systemd.frozen(UNIT) }).await;
    notes.wait_for("keyboard-enter").await;
    assert!(isle.windows().await.iter().any(|w| w.id == notes_id));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_frozen_window_in_view_is_not_sent_the_pointer_and_a_click_releases_it() {
    const UNIT: &str = "app-isle-notes-1.scope";
    let mut isle = start("hold-pointer").await;
    let systemd = Systemd::start(&isle.bus_address()).await.unwrap();
    let notes = isle.client("notes", "eeee66");
    notes.wait_for("keyboard-enter").await;
    let notes_box = isle.wait_for_window("notes").await;
    let a = scope(&isle.dir, UNIT, &[notes.pid()]);
    systemd.add_scope(UNIT, Some(a)).await.unwrap();
    set(&isle, "focus.game-mode-pause", &["notes"]).await;
    let game = isle.client("steam_app_1", "cc3333");
    game.wait_for("keyboard-enter").await;
    let game_id = game_window(&isle, "steam_app_1").await;
    // A windowed game beside the paused window, the pointer resting on that window.
    isle.windows_proxy()
        .await
        .set_box(game_id, 0, 40, 400, 300)
        .await
        .unwrap();
    let test = isle.test().await;
    let (cx, cy) = (
        f64::from(notes_box.x + notes_box.width / 2),
        f64::from(notes_box.y + notes_box.height / 2),
    );
    test.pointer_to(cx, cy).await.unwrap();
    notes.wait_for_part("pointer-enter").await;
    wait_until(|| async { systemd.frozen(UNIT) }).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let stopped = Stopped::new(notes.pid());
    notes.clear();

    for i in 0..200 {
        test.pointer_to(
            cx - 100.0 + f64::from(i % 20) * 10.0,
            cy - 50.0 + f64::from(i / 20) * 10.0,
        )
        .await
        .unwrap();
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        unread(notes.pid()),
        0,
        "a frozen window was sent the pointer"
    );

    // A click on it switches to it, which releases it; the pointer reaches it once thawed.
    drop(stopped);
    test.button(0x110, true).await.unwrap();
    test.button(0x110, false).await.unwrap();
    wait_until(|| async { !systemd.frozen(UNIT) }).await;
    notes.wait_for("keyboard-enter").await;
    notes.wait_for_part("pointer-enter").await;
}

async fn focus_status(isle: &Isle) -> serde_json::Value {
    let proxy = isle_ipc::focus::FocusProxy::new(&isle.bus).await.unwrap();
    serde_json::from_str(&proxy.status().await.unwrap()).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn game_modes_state_says_what_is_held_back_and_what_runs_outside_isle() {
    use futures_util::{FutureExt, StreamExt};
    const UNIT: &str = "app-isle-notes-1.scope";
    let mut isle = start("hold-state").await;
    let systemd = Systemd::start(&isle.bus_address()).await.unwrap();
    let notes = isle.client("notes", "eeee66");
    notes.wait_for("keyboard-enter").await;
    // Chat was opened outside Isle: its only scope is one it made.
    let chat = isle.client("chat", "6677ff");
    chat.wait_for("keyboard-enter").await;
    let a = scope(&isle.dir, UNIT, &[notes.pid()]);
    scope(&isle.dir, "app-chat-1.scope", &[chat.pid()]);
    systemd.add_scope(UNIT, Some(a)).await.unwrap();
    let proxy = isle_ipc::focus::FocusProxy::new(&isle.bus).await.unwrap();
    let mut changed = proxy.receive_changed().await.unwrap();
    set(&isle, "focus.game-mode-pause", &["notes", "chat"]).await;
    wait_until(|| async { focus_status(&isle).await["outside"] == serde_json::json!(["chat"]) })
        .await;
    assert!(
        tokio::time::timeout(Duration::from_secs(2), changed.next())
            .await
            .is_ok(),
        "a list's change is signalled"
    );

    let game = isle.client("steam_app_1", "cc3333");
    game.wait_for("keyboard-enter").await;
    game_window(&isle, "steam_app_1").await;
    wait_until(|| async { focus_status(&isle).await["active"] == "Game Mode" }).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    while changed.next().now_or_never().is_some() {}
    wait_until(|| async { systemd.frozen(UNIT) }).await;
    assert!(
        tokio::time::timeout(Duration::from_secs(2), changed.next())
            .await
            .is_ok(),
        "the hold is signalled"
    );
    let status = focus_status(&isle).await;
    assert_eq!(
        status["held-back"],
        serde_json::json!([{ "app": "notes", "how": "pause" }])
    );
    assert!(!systemd.frozen("app-chat-1.scope"));

    // `isle focus` prints it.
    let out = std::process::Command::new(env!("CARGO"))
        .args([
            "run", "-q", "-p", "isle-cli", "--bin", "isle", "--", "focus", "status",
        ])
        .env("DBUS_SESSION_BUS_ADDRESS", isle.bus_address())
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        text,
        "Game Mode\nPaused: notes\n",
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

const NOTES_SCOPE: &str = "app-isle-notes-1.scope";

/// Notes paused behind a game in front, frozen once the delay has passed.
async fn paused_notes(name: &str) -> (Isle, Systemd, common::Client, u64, common::Client, u64) {
    let mut isle = start(name).await;
    let systemd = Systemd::start(&isle.bus_address()).await.unwrap();
    let notes = isle.client("notes", "eeee66");
    notes.wait_for("keyboard-enter").await;
    let notes_id = isle.wait_for_window("notes").await.id;
    let a = scope(&isle.dir, NOTES_SCOPE, &[notes.pid()]);
    systemd.add_scope(NOTES_SCOPE, Some(a)).await.unwrap();
    set(&isle, "focus.game-mode-pause", &["notes"]).await;
    let game = isle.client("steam_app_1", "cc3333");
    game.wait_for("keyboard-enter").await;
    let game_id = game_window(&isle, "steam_app_1").await;
    wait_until(|| async { systemd.frozen(NOTES_SCOPE) }).await;
    wait_until(|| async {
        !focus_status(&isle).await["held-back"]
            .as_array()
            .unwrap()
            .is_empty()
    })
    .await;
    (isle, systemd, notes, notes_id, game, game_id)
}

fn thawed_at(systemd: &Systemd) -> bool {
    systemd
        .calls()
        .iter()
        .any(|c| c == &format!("thaw {NOTES_SCOPE}"))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_switch_to_a_paused_app_gives_it_the_keyboard_only_once_thawed() {
    let (isle, systemd, notes, notes_id, _game, game_id) = paused_notes("hold-thaw-first").await;
    systemd.set_delay(Duration::from_millis(800));
    notes.clear();
    isle.windows_proxy().await.focus(notes_id).await.unwrap();
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(thawed_at(&systemd), "{:?}", systemd.calls());
    assert!(systemd.frozen(NOTES_SCOPE), "the thaw answered early");
    assert!(
        !notes.printed("keyboard-enter"),
        "focus came before the thaw"
    );
    assert!(isle.window(game_id).await.focused);
    notes.wait_for("keyboard-enter").await;
    assert!(!systemd.frozen(NOTES_SCOPE));

    // A focus asked for while a thaw is out wins over the one waiting on it.
    let (isle, systemd, notes, notes_id, game, game_id) = paused_notes("hold-thaw-overtaken").await;
    systemd.set_delay(Duration::from_millis(800));
    notes.clear();
    game.clear();
    let windows = isle.windows_proxy().await;
    windows.focus(notes_id).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    windows.focus(game_id).await.unwrap();
    wait_until(|| async { !systemd.frozen(NOTES_SCOPE) }).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!notes.printed("keyboard-enter"));
    assert!(isle.window(game_id).await.focused);
}

#[tokio::test(flavor = "multi_thread")]
async fn no_game_frame_waits_on_a_systemd_call() {
    const UNIT: &str = "app-isle-notes-1.scope";
    let mut isle = start("hold-frames").await;
    let systemd = Systemd::start(&isle.bus_address()).await.unwrap();
    systemd.set_delay(Duration::from_secs(2));
    let notes = isle.client("notes", "eeee66");
    notes.wait_for("keyboard-enter").await;
    let a = scope(&isle.dir, UNIT, &[notes.pid()]);
    systemd.add_scope(UNIT, Some(a)).await.unwrap();
    set(&isle, "focus.game-mode-pause", &["notes"]).await;
    let game = isle.client("steam_app_1", "cc3333");
    game.wait_for("keyboard-enter").await;
    game_window(&isle, "steam_app_1").await;
    game.send("count-frames");
    game.send("animate");
    wait_until(|| async { !systemd.calls().is_empty() }).await;
    let quiet = isle.log().len();
    game.clear();
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let frames = game.lines_with("frame").len();
    assert!(
        !systemd.frozen(UNIT),
        "the call answered inside the window measured"
    );
    // The headless display runs at 60 Hz.
    assert!(
        frames >= 80,
        "the game drew {frames} frames in 1.5 s while FreezeUnit was out"
    );
    assert_eq!(isle.job_stalls_since(quiet), Vec::<String>::new());
    wait_until(|| async { systemd.frozen(UNIT) }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn force_quit_thaws_a_paused_app_before_the_kill() {
    const CMD: u32 = 125;
    const OPTION: u32 = 56;
    const ESC: u32 = 1;
    const RETURN: u32 = 28;
    let (isle, systemd, notes, _, _game, _) = paused_notes("hold-force-quit").await;
    systemd.set_delay(Duration::from_millis(800));
    let status = || async {
        serde_json::from_str::<serde_json::Value>(&isle.test().await.force_quit().await.unwrap())
            .unwrap()
    };
    isle.chord(&[CMD, OPTION, ESC]).await;
    wait_until(|| async { status().await["open"] == true }).await;
    isle.test()
        .await
        .force_quit_act("select notes")
        .await
        .unwrap();
    isle.chord(&[RETURN]).await;
    wait_until(|| async { status().await["asking"] == true }).await;
    isle.test().await.force_quit_act("confirm").await.unwrap();
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(thawed_at(&systemd), "{:?}", systemd.calls());
    assert!(!notes.exited(), "killed before the thaw answered");
    wait_until(|| async { notes.exited() }).await;
    assert!(!systemd.frozen(NOTES_SCOPE));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_notifications_action_reaches_a_paused_app_once_thawed() {
    let (isle, systemd, notes, _, _game, _) = paused_notes("hold-notification").await;
    notes.send("notify summary=Reply actions=open:Open");
    let id = loop {
        if let Some(id) = notes
            .lines_with("notified ")
            .first()
            .and_then(|l| l.strip_prefix("notified ")?.parse::<u32>().ok())
        {
            break id;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    systemd.set_delay(Duration::from_millis(800));
    let proxy = isle_ipc::notifications::NotificationsProxy::new(&isle.bus)
        .await
        .unwrap();
    assert!(proxy.invoke(id, "open").await.unwrap());
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(thawed_at(&systemd), "{:?}", systemd.calls());
    assert!(
        !notes.printed_part("action "),
        "the action came before the thaw"
    );
    notes.wait_for(&format!("action {id} open")).await;
    assert!(!systemd.frozen(NOTES_SCOPE));
}

#[tokio::test(flavor = "multi_thread")]
async fn mission_control_and_the_lock_hold_nothing_back() {
    let (isle, systemd, _notes, _, _game, _) = paused_notes("hold-mission-lock").await;
    let desktops = isle_ipc::desktops::DesktopsProxy::new(&isle.bus)
        .await
        .unwrap();
    desktops.mission_control().await.unwrap();
    wait_until(|| async { !systemd.frozen(NOTES_SCOPE) }).await;
    // Closed again, the game in front holds it back after the delay.
    desktops.mission_control().await.unwrap();
    wait_until(|| async { systemd.frozen(NOTES_SCOPE) }).await;

    isle_ipc::session::SessionProxy::new(&isle.bus)
        .await
        .unwrap()
        .lock()
        .await
        .unwrap();
    wait_until(|| async { !systemd.frozen(NOTES_SCOPE) }).await;
    tokio::time::sleep(Duration::from_millis(3500)).await;
    assert!(!systemd.frozen(NOTES_SCOPE), "frozen again under the lock");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_scope_that_does_not_freeze_is_thawed_and_not_held() {
    let mut isle = start("hold-stuck").await;
    let systemd = Systemd::start(&isle.bus_address()).await.unwrap();
    systemd.set_stuck(true);
    let notes = isle.client("notes", "eeee66");
    notes.wait_for("keyboard-enter").await;
    let a = scope(&isle.dir, NOTES_SCOPE, &[notes.pid()]);
    systemd.add_scope(NOTES_SCOPE, Some(a)).await.unwrap();
    set(&isle, "focus.game-mode-pause", &["notes"]).await;
    let game = isle.client("steam_app_1", "cc3333");
    game.wait_for("keyboard-enter").await;
    game_window(&isle, "steam_app_1").await;
    wait_until(|| async { thawed_at(&systemd) }).await;
    let calls = systemd.calls();
    assert_eq!(
        calls,
        vec![
            format!("freeze {NOTES_SCOPE}"),
            format!("thaw {NOTES_SCOPE}")
        ]
    );
    wait_until(|| async { record(&isle).as_array().is_some_and(Vec::is_empty) }).await;
    assert_eq!(
        focus_status(&isle).await["held-back"],
        serde_json::json!([])
    );
    assert!(isle.log().contains("did not freeze"));
}

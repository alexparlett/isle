//! Keep on top: the kept layer, every desktop, the game in front and Mission Control.
#![cfg(feature = "test-hooks")]

mod common;

use common::{Isle, wait_until};
use isle_ipc::{desktops::DesktopsProxy, menus::MenusProxy};
use serde_json::Value;

const CTRL: u32 = 29;
const CMD: u32 = 125;
const P: u32 = 25;
const KEY_2: u32 = 3;
const LEFT: u32 = 105;
const UP: u32 = 103;
const ESCAPE: u32 = 1;

const RED: [u8; 3] = [0xff, 0, 0];
const GREEN: [u8; 3] = [0, 0xff, 0];
const BLUE: [u8; 3] = [0, 0, 0xff];

const PIN: &str = "shortcuts {\n    pin \"Ctrl+Cmd+P\"\n}\n";

/// A window of `app` in `colour` at `rect`.
async fn window(isle: &mut Isle, app: &str, colour: &str, rect: (i32, i32, i32, i32)) -> (common::Client, u64) {
    let client = isle.client(app, colour);
    let id = isle.wait_for_window(app).await.id;
    let windows = isle.windows_proxy().await;
    assert!(windows.set_box(id, rect.0, rect.1, rect.2, rect.3).await.unwrap());
    client.wait_for(&format!("configured {} {}", rect.2, rect.3)).await;
    (client, id)
}

async fn shows(isle: &Isle, at: (usize, usize), colour: [u8; 3]) -> bool {
    isle.shot("HEADLESS-1", "kept").await.at(at.0, at.1) == colour
}

async fn kept_row(isle: &Isle) -> Value {
    let text = MenusProxy::new(&isle.bus).await.unwrap().bar().await.unwrap();
    let bar: Value = serde_json::from_str(&text).unwrap();
    let window = bar["titles"].as_array().unwrap().iter().find(|t| t["label"] == "Window").unwrap().clone();
    window["items"].as_array().unwrap().iter().find(|i| i["label"] == "Keep on top").unwrap().clone()
}

async fn kept_mark(isle: &Isle) -> Value {
    kept_row(isle).await["mark"].clone()
}

async fn mission(isle: &Isle) -> Value {
    serde_json::from_str(&isle.test().await.mission().await.unwrap()).unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_kept_window_stays_over_the_others_on_every_desktop_until_let_go() {
    let mut isle = Isle::start_with("kept", PIN).await;
    let (_red_client, red) = window(&mut isle, "isle.test.Kept", "ff0000", (100, 100, 400, 300)).await;
    isle.chord(&[CTRL, CMD, P]).await;
    wait_until(|| async { kept_mark(&isle).await == "check" }).await;
    assert!(kept_row(&isle).await["hint"].as_str().is_some_and(|h| h.ends_with('P')), "the row shows its chord");

    // A window opened over it, and focused, stays under it.
    let (_green_client, green) = window(&mut isle, "isle.test.Other", "00ff00", (50, 50, 800, 600)).await;
    wait_until(|| async { isle.window(green).await.focused }).await;
    wait_until(|| async { isle.windows().await[0].id == red }).await;
    assert!(shows(&isle, (300, 250), RED).await);
    assert!(shows(&isle, (700, 500), GREEN).await);

    // A new desktop shows it and not the other; with nothing of its own, it takes focus.
    isle.chord(&[CTRL, KEY_2]).await;
    wait_until(|| async { isle.window(green).await.desktop == 1 && !isle.window(green).await.focused }).await;
    wait_until(|| async { shows(&isle, (300, 250), RED).await && !shows(&isle, (700, 500), GREEN).await }).await;
    wait_until(|| async { isle.window(red).await.focused }).await;

    // Let go, it stays on the desktop in view.
    isle.chord(&[CTRL, CMD, P]).await;
    wait_until(|| async { isle.window(red).await.desktop == 2 }).await;
    isle.chord(&[CTRL, LEFT]).await;
    wait_until(|| async { isle.window(green).await.focused }).await;
    wait_until(|| async { shows(&isle, (300, 250), GREEN).await }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn mission_control_lists_a_kept_window_on_every_desktop_and_a_move_lets_it_go() {
    let mut isle = Isle::start_with("kept-mission", PIN).await;
    let (_red_client, red) = window(&mut isle, "isle.test.Kept", "ff0000", (100, 100, 400, 300)).await;
    isle.chord(&[CTRL, CMD, P]).await;
    wait_until(|| async { kept_mark(&isle).await == "check" }).await;
    isle.chord(&[CTRL, KEY_2]).await;
    let (_green_client, green) = window(&mut isle, "isle.test.Other", "00ff00", (600, 100, 400, 300)).await;

    isle.chord(&[CTRL, UP]).await;
    wait_until(|| async { mission(&isle).await["progress"].as_f64() == Some(1.0) }).await;
    let m = mission(&isle).await;
    let desks = m["screens"][0]["desks"].as_array().unwrap();
    assert_eq!(desks.len(), 2, "{m}");
    let on = |d: &Value, id: u64| d["windows"].as_array().unwrap().iter().any(|w| w == id);
    assert!(desks.iter().all(|d| on(d, red)), "kept on every desk: {m}");
    assert!(!on(&desks[0], green) && on(&desks[1], green), "{m}");
    isle.chord(&[ESCAPE]).await;
    wait_until(|| async { mission(&isle).await.is_null() }).await;

    // Moved to one desktop, it is kept no more.
    let desktops = DesktopsProxy::new(&isle.bus).await.unwrap();
    assert!(desktops.move_window(red, 1).await.unwrap());
    wait_until(|| async { isle.window(red).await.desktop == 1 && isle.window(red).await.focused }).await;
    assert_eq!(kept_mark(&isle).await, "none");
    isle.chord(&[CTRL, 106]).await;
    wait_until(|| async { isle.window(green).await.focused }).await;
    wait_until(|| async { !shows(&isle, (300, 250), RED).await }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_kept_window_is_over_a_full_screen_app_and_never_over_a_full_screen_game() {
    let mut isle = Isle::start_with(
        "kept-game",
        &format!("{PIN}windows {{\n    games \"isle.test.Game\"\n}}\n"),
    )
    .await;
    let (red_client, red) = window(&mut isle, "isle.test.Kept", "ff0000", (100, 100, 400, 300)).await;
    isle.chord(&[CTRL, CMD, P]).await;
    wait_until(|| async { kept_mark(&isle).await == "check" }).await;

    let (app_client, app) = window(&mut isle, "isle.test.Wide", "00ff00", (600, 100, 400, 300)).await;
    app_client.send("fullscreen");
    wait_until(|| async { isle.window(app).await.mode == "fullscreen" }).await;
    wait_until(|| async { shows(&isle, (300, 250), RED).await && shows(&isle, (1500, 800), GREEN).await }).await;
    app_client.send("unfullscreen");
    wait_until(|| async { isle.window(app).await.mode == "floating" }).await;

    let (game_client, game) = window(&mut isle, "isle.test.Game", "0000ff", (600, 500, 400, 300)).await;
    wait_until(|| async { isle.window(game).await.game }).await;
    red_client.clear();
    game_client.send("fullscreen");
    wait_until(|| async { isle.window(game).await.mode == "fullscreen" }).await;
    red_client.wait_for_part("suspended").await;
    wait_until(|| async { shows(&isle, (300, 250), BLUE).await }).await;
    // Not even when the kept window is given focus.
    isle.windows_proxy().await.focus(red).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(shows(&isle, (300, 250), BLUE).await);

    game_client.send("unfullscreen");
    wait_until(|| async { isle.window(game).await.mode == "floating" }).await;
    wait_until(|| async { shows(&isle, (300, 250), RED).await }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_kept_window_full_screen_leaves_the_layer_and_comes_back_on_every_desktop() {
    let mut isle = Isle::start_with("kept-full", PIN).await;
    let (red_client, red) = window(&mut isle, "isle.test.Kept", "ff0000", (100, 100, 400, 300)).await;
    isle.chord(&[CTRL, CMD, P]).await;
    wait_until(|| async { kept_mark(&isle).await == "check" }).await;

    red_client.send("fullscreen");
    wait_until(|| async { isle.window(red).await.mode == "fullscreen" }).await;
    assert_eq!(isle.window(red).await.desktop, 2, "on a Space of its own");
    red_client.send("unfullscreen");
    wait_until(|| async { isle.window(red).await.mode == "floating" }).await;
    wait_until(|| async { isle.window(red).await.desktop == 0 }).await;

    isle.chord(&[CTRL, KEY_2]).await;
    let (_green_client, green) = window(&mut isle, "isle.test.Other", "00ff00", (50, 50, 800, 600)).await;
    assert_eq!(isle.window(green).await.desktop, 2);
    wait_until(|| async { shows(&isle, (300, 250), RED).await && shows(&isle, (700, 500), GREEN).await }).await;
}

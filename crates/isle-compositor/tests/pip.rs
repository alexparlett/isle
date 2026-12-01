//! Picture-in-picture: recognised by title or tag, placed in its corner at map, kept in
//! aspect, over every window and desktop, hidden under a full-screen game, and left out of
//! the lists. Needs `--features test-hooks`.
#![cfg(feature = "test-hooks")]

mod common;

use std::fs;

use common::{Isle, wait_until};
use isle_ipc::WindowInfo;

const CTRL: u32 = 29;
const CMD: u32 = 125;
const P: u32 = 25;
const KEY_2: u32 = 3;

const BLUE: [u8; 3] = [0, 0, 0xff];

/// The screen is 1920 × 1080 and the inset `space-l`.
const RIGHT: i32 = 1920 - 16;
const BOTTOM: i32 = 1080 - 16;

fn player(isle: &mut Isle, args: &[&str]) -> common::Client {
    let mut all = vec!["--app-id", "isle.test.Player", "--colour", "0000ff"];
    all.extend_from_slice(args);
    isle.client_with(&all)
}

async fn pip_window(isle: &Isle) -> WindowInfo {
    loop {
        if let Some(w) = isle.windows().await.into_iter().find(|w| w.app_id == "isle.test.Player") {
            return w;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

fn corner_of(w: &WindowInfo) -> (i32, i32) {
    (w.x + w.width, w.y + w.height)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pip_window_opens_in_the_bottom_trailing_corner_at_its_width_and_takes_no_focus() {
    let mut isle = Isle::start("pip-open").await;
    let browser = isle.client("isle.test.Browser", "ff0000");
    browser.wait_for("keyboard-enter").await;
    let b = isle.wait_for_window("isle.test.Browser").await.id;

    let _pip = player(&mut isle, &["--title", "Picture in picture", "--size", "640x360"]);
    let first = pip_window(&isle).await;
    assert_eq!(corner_of(&first), (RIGHT, BOTTOM), "in its corner from its first frame: {first:?}");
    wait_until(|| async { isle.window(first.id).await.width == 480 }).await;
    let w = isle.window(first.id).await;
    assert_eq!((w.width, w.height, corner_of(&w)), (480, 270, (RIGHT, BOTTOM)), "{w:?}");
    assert_eq!(w.desktop, 0, "on every desktop");
    assert!(isle.window(b).await.focused, "the browser keeps the keyboard");
    assert_eq!(isle.windows().await[0].id, w.id, "over the browser");

    // Not in the switcher's apps' windows, nor Mission Control's spread.
    isle.chord(&[CTRL, 103]).await;
    wait_until(|| async {
        let m: serde_json::Value = serde_json::from_str(&isle.test().await.mission().await.unwrap()).unwrap();
        m["progress"].as_f64() == Some(1.0)
    })
    .await;
    let m: serde_json::Value = serde_json::from_str(&isle.test().await.mission().await.unwrap()).unwrap();
    let tiles = m["screens"][0]["tiles"].as_array().unwrap();
    assert!(tiles.iter().all(|t| t["window"] != w.id), "{m}");
    isle.chord(&[1]).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_tag_marks_one_a_second_takes_the_next_corner_and_a_late_title_moves_one() {
    let mut isle = Isle::start("pip-tag").await;
    let _first = player(&mut isle, &["--title", "Picture-in-Picture"]);
    let first = pip_window(&isle).await;
    wait_until(|| async { corner_of(&isle.window(first.id).await) == (RIGHT, BOTTOM) }).await;

    let _second = isle.client_with(&["--app-id", "isle.test.Tagged", "--tag", "picture-in-picture"]);
    let second = isle.wait_for_window("isle.test.Tagged").await;
    assert_eq!(second.x, 16, "the bottom leading corner: {second:?}");
    assert_eq!(second.y + second.height, BOTTOM);

    let late = isle.client("isle.test.Late", "00ff00");
    let w = isle.wait_for_window("isle.test.Late").await;
    assert_eq!(w.desktop, 1);
    late.send("title Picture in picture");
    wait_until(|| async {
        let w = isle.window(w.id).await;
        w.desktop == 0 && w.y == 48 + 16
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn it_reopens_where_it_was_last_left_on_its_screen() {
    let mut isle = Isle::start_prepared("pip-saved", "", |dir| {
        fs::create_dir_all(dir.join("state/isle")).unwrap();
        fs::write(
            dir.join("state/isle/pip.json"),
            r#"{"version":1,"data":{"screens":{"Isle Headless 1":{"corner":"top-left","width":320,"height":180}}}}"#,
        )
        .unwrap();
    })
    .await;
    let _pip = player(&mut isle, &["--title", "Picture in picture", "--size", "640x360"]);
    let w = pip_window(&isle).await;
    wait_until(|| async { isle.window(w.id).await.width == 320 }).await;
    let w = isle.window(w.id).await;
    assert_eq!((w.x, w.y, w.height), (16, 48 + 16, 180), "{w:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn it_is_over_kept_windows_on_every_desktop_and_never_over_a_full_screen_game() {
    let mut isle = Isle::start_with(
        "pip-layers",
        "shortcuts {\n    pin \"Ctrl+Cmd+P\"\n}\nwindows {\n    games \"isle.test.Game\"\n}\n",
    )
    .await;
    let kept = isle.client("isle.test.Kept", "ff0000");
    let k = isle.wait_for_window("isle.test.Kept").await.id;
    let windows = isle.windows_proxy().await;
    assert!(windows.set_box(k, 1300, 700, 600, 360).await.unwrap());
    kept.wait_for("configured 600 360").await;
    isle.chord(&[CTRL, CMD, P]).await;

    let _pip = player(&mut isle, &["--title", "Picture in picture"]);
    let w = pip_window(&isle).await;
    wait_until(|| async { isle.window(w.id).await.width == 480 }).await;
    let at = (1700, 1000);
    let shot = isle.shot("HEADLESS-1", "pip-over-kept").await;
    assert_eq!(shot.at(at.0, at.1), BLUE, "over the kept window");

    isle.chord(&[CTRL, KEY_2]).await;
    wait_until(|| async { isle.shot("HEADLESS-1", "pip-desktop-2").await.at(at.0, at.1) == BLUE }).await;

    let game = isle.client("isle.test.Game", "00ff00");
    let g = isle.wait_for_window("isle.test.Game").await.id;
    wait_until(|| async { isle.window(g).await.game }).await;
    game.send("fullscreen");
    wait_until(|| async { isle.window(g).await.mode == "fullscreen" }).await;
    wait_until(|| async { isle.shot("HEADLESS-1", "pip-game").await.at(at.0, at.1) == [0, 0xff, 0] }).await;
    game.send("unfullscreen");
    wait_until(|| async { isle.window(g).await.mode == "floating" }).await;
    wait_until(|| async { isle.shot("HEADLESS-1", "pip-back").await.at(at.0, at.1) == BLUE }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pip_window_is_left_out_of_session_restore() {
    let restore = |_: &std::path::Path| vec![("ISLE_RESTORE".to_owned(), "manual".to_owned())];
    let mut isle = Isle::start_env("pip-restore", "", |dir| {
        let client = env!("CARGO_BIN_EXE_isle-test-client");
        fs::write(
            dir.join("data/applications/isle.test.Player.desktop"),
            format!("[Desktop Entry]\nType=Application\nName=Player\nExec={client} --app-id isle.test.Player\n"),
        )
        .unwrap();
    }, restore)
    .await;
    isle.test().await.restore_now().await.unwrap();
    let _main = player(&mut isle, &["--title", "Player"]);
    isle.wait_for_window("isle.test.Player").await;
    let _pip = player(&mut isle, &["--title", "Picture in picture"]);
    wait_until(|| async { isle.windows().await.iter().filter(|w| w.app_id == "isle.test.Player").count() == 2 }).await;
    wait_until(|| async {
        let s: serde_json::Value =
            serde_json::from_str(&isle.test().await.restore_status().await.unwrap()).unwrap();
        s["record"]["apps"].as_array().is_some_and(|apps| {
            apps.iter().any(|a| a["id"] == "isle.test.Player" && a["windows"].as_array().unwrap().len() == 1)
        })
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn when_its_screen_goes_it_takes_the_same_corner_of_the_screen_with_focus() {
    let mut isle = Isle::start("pip-screen-goes").await;
    let test = isle.test().await;
    test.add_output("HEADLESS-2", "Isle", "Headless", "2", 1280, 720).await.unwrap();
    test.pointer_to(2500.0, 300.0).await.unwrap();
    let _pip = player(&mut isle, &["--title", "Picture in picture"]);
    let w = pip_window(&isle).await;
    // A third of the 1280 screen's width is the ceiling there.
    wait_until(|| async { isle.window(w.id).await.width == 422 }).await;
    let w = isle.window(w.id).await;
    assert_eq!(w.output, "HEADLESS-2", "{w:?}");
    test.pointer_to(500.0, 300.0).await.unwrap();
    assert!(test.remove_output("HEADLESS-2").await.unwrap());
    wait_until(|| async { corner_of(&isle.window(w.id).await) == (RIGHT, BOTTOM) }).await;
}

const OPTION: u32 = 56;
const U: u32 = 22;
const RIGHT_KEY: u32 = 106;
const ESCAPE: u32 = 1;
const LEFT_BUTTON: u32 = 272;

/// A picture-in-picture window in the bottom trailing corner at 480 × 270.
async fn settled_pip(isle: &mut Isle) -> (common::Client, u64) {
    let client = player(isle, &["--title", "Picture in picture", "--size", "640x360"]);
    let id = pip_window(isle).await.id;
    wait_until(|| async {
        let w = isle.window(id).await;
        w.width == 480 && corner_of(&w) == (RIGHT, BOTTOM)
    })
    .await;
    (client, id)
}

fn centre(w: &WindowInfo) -> (f64, f64) {
    (w.x as f64 + w.width as f64 / 2.0, w.y as f64 + w.height as f64 / 2.0)
}

/// Presses on `id`, which the client turns into its own move, and moves to `to` over
/// `steps`, pausing `pause_ms` between them; released by the caller.
async fn press_and_move(isle: &Isle, client: &common::Client, id: u64, to: (f64, f64), steps: u32, pause_ms: u64) {
    let test = isle.test().await;
    let from = centre(&isle.window(id).await);
    client.send("move-on-press");
    // The client does not answer it; a client drawing every frame reads it a moment later.
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    test.pointer_to(from.0, from.1).await.unwrap();
    test.button(LEFT_BUTTON, true).await.unwrap();
    client.wait_for("button 272 pressed").await;
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    for step in 1..=steps {
        let f = step as f64 / steps as f64;
        test.pointer_to(from.0 + (to.0 - from.0) * f, from.1 + (to.1 - from.1) * f).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(pause_ms)).await;
    }
}

async fn top_right(isle: &Isle, id: u64) -> bool {
    let w = isle.window(id).await;
    w.x + w.width == RIGHT && w.y == 48 + 16
}

#[tokio::test(flavor = "multi_thread")]
async fn a_drag_settles_in_the_nearest_corner_and_a_throw_in_the_one_it_heads_for() {
    let mut isle = Isle::start("pip-snap").await;
    let (client, id) = settled_pip(&mut isle).await;
    let test = isle.test().await;

    // Slowly into the top trailing quarter, held still, released.
    press_and_move(&isle, &client, id, (1300.0, 300.0), 8, 20).await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    test.button(LEFT_BUTTON, false).await.unwrap();
    wait_until(|| async { top_right(&isle, id).await }).await;
    wait_until(|| async {
        fs::read_to_string(isle.dir.join("state/isle/pip.json")).is_ok_and(|t| t.contains("top-right"))
    })
    .await;

    // Flung toward the bottom leading corner, released still in the top trailing quarter.
    press_and_move(&isle, &client, id, (1500.0, 380.0), 4, 2).await;
    test.button(LEFT_BUTTON, false).await.unwrap();
    wait_until(|| async {
        let w = isle.window(id).await;
        w.x == 16 && w.y + w.height == BOTTOM
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_playing_video_follows_the_pointer_while_dragged() {
    let mut isle = Isle::start("pip-playing").await;
    let (client, id) = settled_pip(&mut isle).await;
    client.send("animate");
    press_and_move(&isle, &client, id, (900.0, 500.0), 8, 20).await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let w = isle.window(id).await;
    assert_eq!(centre(&w), (900.0, 500.0), "under the pointer, not back in its corner: {w:?}");
    isle.test().await.button(LEFT_BUTTON, false).await.unwrap();
    wait_until(|| async {
        let w = isle.window(id).await;
        (w.x, w.y) == (16, 48 + 16)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn released_with_cmd_it_stays_where_dropped_and_reopens_there() {
    let mut isle = Isle::start("pip-free").await;
    let (client, id) = settled_pip(&mut isle).await;
    let test = isle.test().await;
    press_and_move(&isle, &client, id, (900.0, 500.0), 8, 20).await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    test.key(CMD, true).await.unwrap();
    test.button(LEFT_BUTTON, false).await.unwrap();
    test.key(CMD, false).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    let w = isle.window(id).await;
    assert_eq!(centre(&w), (900.0, 500.0), "where it was dropped: {w:?}");
    wait_until(|| async {
        fs::read_to_string(isle.dir.join("state/isle/pip.json")).is_ok_and(|t| t.contains("\"free\""))
    })
    .await;

    client.send("quit");
    wait_until(|| async { isle.windows().await.is_empty() }).await;
    let _again = player(&mut isle, &["--title", "Picture in picture", "--size", "640x360"]);
    let again = pip_window(&isle).await;
    assert_eq!(centre(&again).1, 500.0, "{again:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_quarter_chord_moves_it_to_that_corner_and_its_menu_offers_corners() {
    let mut isle = Isle::start("pip-keys").await;
    let (_client, id) = settled_pip(&mut isle).await;
    isle.windows_proxy().await.focus(id).await.unwrap();
    wait_until(|| async { isle.window(id).await.focused }).await;
    isle.chord(&[CTRL, OPTION, U]).await;
    wait_until(|| async {
        let w = isle.window(id).await;
        (w.x, w.y, w.mode.as_str()) == (16, 48 + 16, "floating")
    })
    .await;

    let menus = isle_ipc::menus::MenusProxy::new(&isle.bus).await.unwrap();
    let bar: serde_json::Value = serde_json::from_str(&menus.bar().await.unwrap()).unwrap();
    let window = bar["titles"].as_array().unwrap().iter().find(|t| t["label"] == "Window").unwrap();
    let labels: Vec<&str> = window["items"].as_array().unwrap().iter().filter_map(|i| i["label"].as_str()).collect();
    assert_eq!(&labels[..3], ["Move to corner", "Resize", "Close"], "{labels:?}");
    assert!(!labels.contains(&"Keep on top"));
    assert!(menus.activate(&["Window", "Move to corner", "Bottom right"]).await.unwrap());
    wait_until(|| async { corner_of(&isle.window(id).await) == (RIGHT, BOTTOM) }).await;

    // Resize by keys keeps aspect and corner; Escape undoes.
    assert!(menus.activate(&["Window", "Resize"]).await.unwrap());
    isle.chord(&[RIGHT_KEY]).await;
    wait_until(|| async {
        let w = isle.window(id).await;
        w.width == 496 && w.height == 279 && corner_of(&w) == (RIGHT, BOTTOM)
    })
    .await;
    isle.chord(&[ESCAPE]).await;
    wait_until(|| async { isle.window(id).await.width == 480 }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_resize_keeps_its_aspect_and_corner_between_floor_and_ceiling() {
    let mut isle = Isle::start("pip-resize").await;
    let (client, id) = settled_pip(&mut isle).await;
    let test = isle.test().await;
    let w = isle.window(id).await;
    client.send("resize-on-press top-left");
    test.pointer_to(w.x as f64 + 4.0, w.y as f64 + 4.0).await.unwrap();
    test.button(LEFT_BUTTON, true).await.unwrap();
    client.wait_for("button 272 pressed").await;
    // The client asks for the resize after its press arrives.
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    for step in 1..=4 {
        test.pointer_to(w.x as f64 + 4.0 - 20.0 * step as f64, w.y as f64 + 4.0).await.unwrap();
    }
    test.button(LEFT_BUTTON, false).await.unwrap();
    wait_until(|| async {
        let w = isle.window(id).await;
        w.width == 560 && w.height == 315 && corner_of(&w) == (RIGHT, BOTTOM)
    })
    .await;

    // Far past the ceiling: a third of the screen's width.
    let w = isle.window(id).await;
    client.send("resize-on-press top-left");
    test.pointer_to(w.x as f64 + 4.0, w.y as f64 + 4.0).await.unwrap();
    test.button(LEFT_BUTTON, true).await.unwrap();
    client.wait_for("button 272 pressed").await;
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    test.pointer_to(100.0, 100.0).await.unwrap();
    test.button(LEFT_BUTTON, false).await.unwrap();
    wait_until(|| async {
        let w = isle.window(id).await;
        w.width == 634 && w.height == 357 && corner_of(&w) == (RIGHT, BOTTOM)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_free_one_resized_from_its_top_leading_corner_keeps_its_bottom_trailing_one() {
    let mut isle = Isle::start("pip-free-resize").await;
    let (client, id) = settled_pip(&mut isle).await;
    let test = isle.test().await;
    press_and_move(&isle, &client, id, (900.0, 500.0), 8, 20).await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    test.key(CMD, true).await.unwrap();
    test.button(LEFT_BUTTON, false).await.unwrap();
    test.key(CMD, false).await.unwrap();
    wait_until(|| async { centre(&isle.window(id).await) == (900.0, 500.0) }).await;

    let w = isle.window(id).await;
    let (right, bottom) = corner_of(&w);
    client.send("resize-on-press top-left");
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    test.pointer_to(w.x as f64 + 4.0, w.y as f64 + 4.0).await.unwrap();
    test.button(LEFT_BUTTON, true).await.unwrap();
    client.wait_for("button 272 pressed").await;
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    for step in 1..=4 {
        test.pointer_to(w.x as f64 + 4.0 - 20.0 * step as f64, w.y as f64 + 4.0).await.unwrap();
    }
    test.button(LEFT_BUTTON, false).await.unwrap();
    wait_until(|| async {
        let w = isle.window(id).await;
        w.width == 560 && corner_of(&w) == (right, bottom)
    })
    .await;
    wait_until(|| async {
        fs::read_to_string(isle.dir.join("state/isle/pip.json")).is_ok_and(|t| t.contains("\"width\": 560"))
    })
    .await;
}

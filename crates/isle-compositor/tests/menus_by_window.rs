#![cfg(feature = "test-hooks")]

mod common;

use std::time::Duration;

use common::{Isle, wait_until};
use isle_ipc::shell::ShellProxy;

const ESC: u32 = 1;
const ENTER: u32 = 28;
const DOWN: u32 = 108;
const RIGHT: u32 = 106;
const LEFT_BUTTON: u32 = 272;

async fn menu_surface(isle: &Isle) -> Option<isle_ipc::SurfaceInfo> {
    let shell = ShellProxy::new(&isle.bus).await.unwrap();
    shell.list().await.unwrap().into_iter().find(|s| s.name == "window-menu" && s.open)
}

#[tokio::test(flavor = "multi_thread")]
async fn a_window_s_menu_opens_by_the_press_and_its_choice_reaches_the_app() {
    let mut isle = Isle::start("menus-by-window").await;
    let client = isle.client_with(&["--app-id", "isle.test.Menus", "--colour", "3366ff", "--appmenu"]);
    client.wait_for("menus exported").await;
    client.wait_for("keyboard-enter").await;
    let w = isle.wait_for_window("isle.test.Menus").await;

    client.send("menu 40 60");
    wait_until(|| async { menu_surface(&isle).await.is_some() }).await;
    let surface = menu_surface(&isle).await.unwrap();
    let theme_margin = surface.x - (w.x + 40);
    assert!(theme_margin <= 0 && theme_margin > -64, "opened at the press: {surface:?} {w:?}");

    // File ▸ New, from the keyboard the menu took.
    isle.chord(&[DOWN]).await;
    isle.chord(&[RIGHT]).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    isle.chord(&[ENTER]).await;
    client.wait_for("menu activated New").await;
    client.wait_for("menu closed").await;
    wait_until(|| async { menu_surface(&isle).await.is_none() }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_press_outside_a_window_s_menu_closes_it_and_reaches_nothing() {
    let mut isle = Isle::start("menus-by-window-outside").await;
    let client = isle.client_with(&["--app-id", "isle.test.Menus", "--colour", "3366ff", "--appmenu"]);
    client.wait_for("menus exported").await;
    client.wait_for("keyboard-enter").await;
    let w = isle.wait_for_window("isle.test.Menus").await;

    client.send("menu 20 20");
    wait_until(|| async { menu_surface(&isle).await.is_some() }).await;
    client.clear();
    let test = isle.test().await;
    // Inside the window, clear of the menu.
    test.pointer_to((w.x + w.width - 10) as f64, (w.y + w.height - 10) as f64).await.unwrap();
    test.button(LEFT_BUTTON, true).await.unwrap();
    test.button(LEFT_BUTTON, false).await.unwrap();
    client.wait_for("menu closed").await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(!client.printed("button 272 pressed"), "the press that closed the menu is its own");
    wait_until(|| async { menu_surface(&isle).await.is_none() }).await;

    client.send("menu 20 20");
    wait_until(|| async { menu_surface(&isle).await.is_some() }).await;
    isle.chord(&[ESC]).await;
    client.wait_for("menu closed").await;
    client.clear();
    isle.chord(&[DOWN]).await;
    client.wait_for("key 108 pressed").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_menu_at_the_screen_s_trailing_edge_opens_to_the_left_of_the_press() {
    let mut isle = Isle::start("menus-by-window-edge").await;
    let client = isle.client_with(&["--app-id", "isle.test.Menus", "--colour", "3366ff", "--appmenu"]);
    client.wait_for("menus exported").await;
    client.wait_for("keyboard-enter").await;
    let w = isle.wait_for_window("isle.test.Menus").await;
    let screen = 1920 - w.x;

    client.send(&format!("menu {} 20", screen - 30));
    wait_until(|| async { menu_surface(&isle).await.is_some() }).await;
    let surface = menu_surface(&isle).await.unwrap();
    // The surface reaches past the menu by the shadow's room.
    let right = surface.x + surface.width;
    assert!((1890..1890 + 64).contains(&right), "its trailing edge on the press: {surface:?}");
    assert!(surface.x < 1890 - 200, "opened to the left: {surface:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_standard_item_in_a_window_s_menu_is_run_by_isle() {
    let mut isle = Isle::start("menus-by-window-role").await;
    let client = isle.client_with(&["--app-id", "isle.test.Menus", "--colour", "3366ff", "--appmenu"]);
    client.wait_for("menus exported").await;
    client.wait_for("keyboard-enter").await;
    isle.wait_for_window("isle.test.Menus").await;

    client.send("context 20 20");
    wait_until(|| async { menu_surface(&isle).await.is_some() }).await;
    // Cut, Copy, Close Window.
    for _ in 0..3 {
        isle.chord(&[DOWN]).await;
    }
    isle.chord(&[ENTER]).await;
    client.wait_for("menu closed").await;
    wait_until(|| async { !isle.windows().await.iter().any(|w| w.app_id == "isle.test.Menus") }).await;
    assert!(!client.printed_part("context chose"), "Isle closed the window; the app was not asked");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_window_s_menu_the_app_changes_while_open_is_drawn_again() {
    let mut isle = Isle::start("menus-by-window-change").await;
    let client = isle.client_with(&["--app-id", "isle.test.Menus", "--colour", "3366ff", "--appmenu"]);
    client.wait_for("menus exported").await;
    client.wait_for("keyboard-enter").await;
    isle.wait_for_window("isle.test.Menus").await;

    client.send("context 20 20");
    wait_until(|| async { menu_surface(&isle).await.is_some() }).await;
    client.send("context-change");
    tokio::time::sleep(Duration::from_millis(400)).await;
    // Cut, Copy, Paste.
    for _ in 0..3 {
        isle.chord(&[DOWN]).await;
    }
    isle.chord(&[ENTER]).await;
    client.wait_for("context chose 4").await;
    assert!(isle.windows().await.iter().any(|w| w.app_id == "isle.test.Menus"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_keyboard_opened_menu_selects_its_first_item_and_its_choice_comes_before_closed() {
    let mut isle = Isle::start("menus-by-window-key").await;
    let client = isle.client_with(&["--app-id", "isle.test.Menus", "--colour", "3366ff", "--appmenu"]);
    client.wait_for("menus exported").await;
    client.wait_for("keyboard-enter").await;
    isle.wait_for_window("isle.test.Menus").await;

    client.send("context-key 20 20");
    wait_until(|| async { menu_surface(&isle).await.is_some() }).await;
    isle.chord(&[ENTER]).await;
    client.wait_for("context chose 1").await;
    client.wait_for("menu closed").await;
    let lines = client.lines_with("");
    let at = |line: &str| lines.iter().position(|l| l == line).unwrap();
    assert!(at("context chose 1") < at("menu closed"), "the choice reaches the app before closed: {lines:?}");
}

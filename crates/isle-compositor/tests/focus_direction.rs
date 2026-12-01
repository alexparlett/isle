//! Focus by direction: the cone, windows not seen skipped, the next screen, picture in
//! picture. Needs `--features test-hooks`.
#![cfg(feature = "test-hooks")]

mod common;

use common::{Isle, wait_until};

const CTRL: u32 = 29;
const OPTION: u32 = 56;
const CMD: u32 = 125;
const H: u32 = 35;
const J: u32 = 36;
const K: u32 = 37;
const L: u32 = 38;

const CHORDS: &str = "shortcuts {\n    focus-left \"Ctrl+Option+Cmd+H\"\n    focus-down \"Ctrl+Option+Cmd+J\"\n    focus-up \"Ctrl+Option+Cmd+K\"\n    focus-right \"Ctrl+Option+Cmd+L\"\n}\n";

async fn window(isle: &mut Isle, app: &str, rect: (i32, i32, i32, i32)) -> (common::Client, u64) {
    let client = isle.client(app, "3366ff");
    let id = isle.wait_for_window(app).await.id;
    assert!(isle.windows_proxy().await.set_box(id, rect.0, rect.1, rect.2, rect.3).await.unwrap());
    client.wait_for(&format!("configured {} {}", rect.2, rect.3)).await;
    (client, id)
}

async fn go(isle: &Isle, key: u32) {
    isle.chord(&[CTRL, OPTION, CMD, key]).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn focus_moves_to_the_nearest_window_seen_in_the_direction_across_screens() {
    let mut isle = Isle::start_with("focus-direction", CHORDS).await;
    isle.test().await.add_output("HEADLESS-2", "Isle", "Headless", "2", 1280, 720).await.unwrap();
    let (_a, a) = window(&mut isle, "isle.test.A", (100, 300, 400, 300)).await;
    let (_m, m) = window(&mut isle, "isle.test.Minimised", (700, 300, 300, 300)).await;
    let (_b, b) = window(&mut isle, "isle.test.B", (1200, 300, 400, 300)).await;
    let (_e, e) = window(&mut isle, "isle.test.E", (2200, 300, 400, 300)).await;
    assert!(isle.windows_proxy().await.minimise(m).await.unwrap());
    isle.windows_proxy().await.focus(a).await.unwrap();
    wait_until(|| async { isle.window(a).await.focused }).await;
    // Opened on the screen with focus, in its bottom trailing corner, without taking it.
    let _pip = isle.client_with(&["--app-id", "isle.test.Pip", "--title", "Picture in picture"]);
    let pip = isle.wait_for_window("isle.test.Pip").await.id;

    // The minimised window between them is passed over; the one found comes to the front.
    go(&isle, L).await;
    wait_until(|| async { isle.window(b).await.focused }).await;
    let front: Vec<u64> = isle.windows().await.iter().map(|w| w.id).collect();
    assert!(front.iter().position(|id| *id == b) < front.iter().position(|id| *id == a), "raised: {front:?}");

    // Past the screen's edge, and back to the nearest in the cone: picture in picture in its
    // corner, nearer than B.
    go(&isle, L).await;
    wait_until(|| async { isle.window(e).await.focused }).await;
    go(&isle, H).await;
    wait_until(|| async { isle.window(pip).await.focused }).await;
    go(&isle, K).await;
    wait_until(|| async { isle.window(b).await.focused }).await;

    go(&isle, J).await;
    wait_until(|| async { isle.window(pip).await.focused }).await;
    go(&isle, K).await;
    wait_until(|| async { isle.window(b).await.focused }).await;

    // Nothing above: focus stays.
    go(&isle, K).await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(isle.window(b).await.focused);
}

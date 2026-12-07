//! X11 tray icons through `isle-xembed`: docked, shown in Control Centre's tray, never
//! drawn, pressed, redrawn and gone with their client. Needs `--features test-hooks`,
//! Xwayland on the path and `isle-xembed` built beside the compositor.
#![cfg(feature = "test-hooks")]

mod common;

use common::{Isle, wait_until};

const RED: [u8; 3] = [0xff, 0, 0];

async fn tray(isle: &Isle) -> Vec<serde_json::Value> {
    isle.island_output().await["panel"]["tray"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

async fn item(isle: &Isle, title: &str) -> serde_json::Value {
    wait_until(|| async {
        tray(isle)
            .await
            .iter()
            .any(|t| t["title"] == title && t["icon"].is_string())
    })
    .await;
    tray(isle)
        .await
        .into_iter()
        .find(|t| t["title"] == title)
        .unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn an_xembed_icon_is_a_tray_item_that_is_pressed_redrawn_and_never_drawn() {
    let mut isle = Isle::start("xembed").await;
    let icon = isle
        .x11_client(&[
            "--class",
            "isle.test.Icon",
            "--title",
            "Test Icon",
            "--dock",
            "--argb",
            "--size",
            "32x32",
            "--colour",
            "ff0000",
        ])
        .await;
    icon.wait_for("embedded").await;
    isle.open_panel(None).await;
    let first = item(&isle, "Test Icon").await;
    let key = first["key"].as_str().unwrap().to_owned();
    let path = first["icon"].as_str().unwrap().to_owned();
    assert!(std::path::Path::new(&path).exists(), "its pixmap as a file");

    // Its container sits at the root's corner and is never drawn there.
    let shot = isle.shot("HEADLESS-1", "xembed").await;
    assert_ne!(shot.at(8, 16), RED, "the icon on the screen");

    isle.panel(serde_json::json!({ "tray": [key, "primary"] }))
        .await;
    icon.wait_for("button 1 pressed").await;
    wait_until(|| async { isle.island_output().await["panel"].is_null() }).await;

    isle.open_panel(None).await;
    isle.panel(serde_json::json!({ "tray": [key, "middle"] }))
        .await;
    icon.wait_for("button 2 pressed").await;
    isle.panel(serde_json::json!({ "tray": [key, "scroll", 2] }))
        .await;
    icon.wait_for("button 5 pressed").await;
    // A right press on an item without a menu is the program's own menu, so Control
    // Centre gets out of its way.
    isle.panel(serde_json::json!({ "tray": [key, "secondary"] }))
        .await;
    icon.wait_for("button 3 pressed").await;
    wait_until(|| async { isle.island_output().await["panel"].is_null() }).await;

    isle.open_panel(None).await;
    icon.send("colour 00ff00");
    wait_until(|| async {
        tray(&isle)
            .await
            .first()
            .is_some_and(|t| t["icon"].as_str().is_some_and(|p| p != path))
    })
    .await;

    icon.send("quit");
    wait_until(|| async { tray(&isle).await.is_empty() }).await;
}

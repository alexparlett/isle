//! Stage Manager: one set on the stage, the rest parked, activation swapping them, the
//! column and Mission Control's sets. Needs `--features test-hooks`.
#![cfg(feature = "test-hooks")]

mod common;

use common::{Isle, wait_until};
use isle_ipc::shell::ShellProxy;
use serde_json::Value;

async fn mission(isle: &Isle) -> Value {
    serde_json::from_str(&isle.test().await.mission().await.unwrap()).unwrap()
}

async fn column_open(isle: &Isle) -> bool {
    ShellProxy::new(&isle.bus)
        .await
        .unwrap()
        .list()
        .await
        .unwrap()
        .iter()
        .any(|s| s.name == "stage" && s.open)
}

async fn centre(isle: &Isle) -> [u8; 3] {
    isle.shot("HEADLESS-1", "stage").await.at(960, 600)
}

#[tokio::test(flavor = "multi_thread")]
async fn one_set_holds_the_stage_and_activating_another_swaps_it_in() {
    let mut isle = Isle::start_with(
        "stage",
        "stage-manager {\n    recent-apps #true\n}\n",
    )
    .await;
    let _red = isle.client("isle.test.Red", "ff0000");
    let red = isle.wait_for_window("isle.test.Red").await.id;
    let _green = isle.client("isle.test.Green", "00ff00");
    let green = isle.wait_for_window("isle.test.Green").await.id;
    let proxy = isle_ipc::desktops::DesktopsProxy::new(&isle.bus).await.unwrap();
    assert!(proxy.set_stage("", 1, true).await.unwrap());

    // Green was used last: its set is on the stage, centred in the area beside the column.
    wait_until(|| async { centre(&isle).await == [0, 255, 0] }).await;
    wait_until(|| async { column_open(&isle).await }).await;
    isle.shot("HEADLESS-1", "column").await;
    let g = isle.window(green).await;
    assert!(g.x >= 192, "clear of the column: {}", g.x);

    isle.windows_proxy().await.focus(red).await.unwrap();
    wait_until(|| async { centre(&isle).await == [255, 0, 0] }).await;

    // Mission Control spreads both, clustered by set.
    proxy.mission_control().await.unwrap();
    wait_until(|| async {
        mission(&isle).await["screens"][0]["clusters"]
            .as_array()
            .is_some_and(|c| c.len() == 2)
    })
    .await;
    proxy.mission_control().await.unwrap();
    wait_until(|| async { mission(&isle).await.is_null() }).await;

    // Off again: both shown where they are.
    assert!(proxy.set_stage("", 1, false).await.unwrap());
    wait_until(|| async { !column_open(&isle).await }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_window_joins_its_apps_set_on_the_stage() {
    let mut isle = Isle::start("stage-map").await;
    let _red = isle.client("isle.test.Red", "ff0000");
    isle.wait_for_window("isle.test.Red").await;
    let proxy = isle_ipc::desktops::DesktopsProxy::new(&isle.bus).await.unwrap();
    assert!(proxy.set_stage("", 1, true).await.unwrap());
    let _green = isle.client("isle.test.Green", "00ff00");
    isle.wait_for_window("isle.test.Green").await;
    wait_until(|| async { centre(&isle).await == [0, 255, 0] }).await;
    // The column stays hidden with recent apps off.
    assert!(!column_open(&isle).await);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_column_goes_with_its_desktop() {
    let mut isle = Isle::start_with(
        "stage-switch",
        "stage-manager {\n    recent-apps #true\n}\n",
    )
    .await;
    let _red = isle.client("isle.test.Red", "ff0000");
    isle.wait_for_window("isle.test.Red").await;
    let _green = isle.client("isle.test.Green", "00ff00");
    let green = isle.wait_for_window("isle.test.Green").await.id;
    let proxy = isle_ipc::desktops::DesktopsProxy::new(&isle.bus).await.unwrap();
    assert!(proxy.set_stage("", 1, true).await.unwrap());
    wait_until(|| async { column_open(&isle).await }).await;

    // A plain desktop has no column; back on Stage Manager's it returns.
    assert_eq!(proxy.add("").await.unwrap(), 2);
    assert!(proxy.switch("", 2).await.unwrap());
    wait_until(|| async { !column_open(&isle).await }).await;
    assert!(proxy.switch("", 1).await.unwrap());
    wait_until(|| async { column_open(&isle).await }).await;

    // Nor does a full-screen Space.
    assert!(proxy.set_full_screen(green, true).await.unwrap());
    wait_until(|| async { !column_open(&isle).await }).await;
    assert!(proxy.set_full_screen(green, false).await.unwrap());
    wait_until(|| async { column_open(&isle).await }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_parked_window_moved_to_a_plain_desktop_is_shown_there() {
    let mut isle = Isle::start_with(
        "stage-move",
        "stage-manager {\n    recent-apps #true\n}\n",
    )
    .await;
    let _red = isle.client("isle.test.Red", "ff0000");
    let red = isle.wait_for_window("isle.test.Red").await.id;
    let _green = isle.client("isle.test.Green", "00ff00");
    isle.wait_for_window("isle.test.Green").await;
    let proxy = isle_ipc::desktops::DesktopsProxy::new(&isle.bus).await.unwrap();
    assert!(proxy.set_stage("", 1, true).await.unwrap());
    wait_until(|| async { centre(&isle).await == [0, 255, 0] }).await;

    // Red is parked; moved to desktop 2 it is shown there and leaves the column.
    assert_eq!(proxy.add("").await.unwrap(), 2);
    assert!(proxy.move_window(red, 2).await.unwrap());
    wait_until(|| async {
        let r = isle.window(red).await;
        isle.shot("HEADLESS-1", "moved")
            .await
            .at((r.x + r.width / 2) as usize, (r.y + r.height / 2) as usize)
            == [255, 0, 0]
    })
    .await;
    assert!(proxy.switch("", 1).await.unwrap());
    wait_until(|| async { centre(&isle).await == [0, 255, 0] }).await;
    assert!(!column_open(&isle).await);
}

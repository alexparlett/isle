//! The on-screen keyboard: its keys through the engine, its latch, its clicks that keep
//! focus, where it floats and the lock's own. Needs `--features test-hooks`.
#![cfg(feature = "test-hooks")]

use isle_ipc::{session::SessionProxy, settings::SettingsProxy};

mod common;

use common::{Isle, wait_until};

const LEFT: u32 = 0x110;

async fn osk(isle: &Isle) -> serde_json::Value {
    serde_json::from_str(&isle.test().await.osk().await.unwrap()).unwrap()
}

/// Focus leaves `app`'s window for another and comes back, so a field it made since is
/// entered, as one made before focus is.
async fn refocus(isle: &mut Isle, app: &str) {
    let window = isle.wait_for_window(app).await;
    let other = isle.client_with(&["--app-id", "isle.test.Other", "--size", "100x80"]);
    other.wait_for("keyboard-enter").await;
    let windows = isle.windows_proxy().await;
    assert!(windows.focus(window.id).await.unwrap());
    std::mem::forget(other);
}

async fn set(isle: &Isle, key: &str, on: bool) {
    SettingsProxy::new(&isle.bus)
        .await
        .unwrap()
        .set(key, &zvariant::Value::from(on))
        .await
        .unwrap();
}

async fn show(isle: &Isle) {
    set(isle, "keyboard.on-screen-keyboard", true).await;
    wait_until(|| async { osk(isle).await["session"]["open"] == true }).await;
}

/// The centre of the panel's key whose kind and code or name match.
async fn key_at(isle: &Isle, panel: &str, kind: &str, code: Option<u32>, name: Option<&str>) -> (f64, f64) {
    let state = osk(isle).await;
    let key = state[panel]["keys"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| {
            k["kind"] == kind
                && code.is_none_or(|c| k["code"] == c)
                && name.is_none_or(|n| k["name"] == n)
        })
        .unwrap_or_else(|| panic!("no {kind} key {code:?} {name:?} in {state}"))
        .clone();
    (key["x"].as_f64().unwrap(), key["y"].as_f64().unwrap())
}

async fn click(isle: &Isle, at: (f64, f64)) {
    let test = isle.test().await;
    test.pointer_to(at.0, at.1).await.unwrap();
    test.button(LEFT, true).await.unwrap();
    test.button(LEFT, false).await.unwrap();
}

async fn click_char(isle: &Isle, code: u32) {
    let at = key_at(isle, "session", "char", Some(code), None).await;
    click(isle, at).await;
}

async fn click_modifier(isle: &Isle, name: &str) {
    let at = key_at(isle, "session", "modifier", None, Some(name)).await;
    click(isle, at).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_key_types_into_the_focused_window_and_the_click_keeps_focus() {
    let mut isle = Isle::start("osk-type").await;
    let client = isle.client("isle.test.Osk", "3366ff");
    client.wait_for("keyboard-enter").await;
    show(&isle).await;
    client.clear();
    // q has no accents: down on press, up on release.
    let at = key_at(&isle, "session", "char", Some(16), None).await;
    let test = isle.test().await;
    test.pointer_to(at.0, at.1).await.unwrap();
    test.button(LEFT, true).await.unwrap();
    client.wait_for("key 16 pressed").await;
    assert!(!client.printed("key 16 released"), "held while the button is");
    assert_eq!(osk(&isle).await["session"]["pressed"], 16);
    test.button(LEFT, false).await.unwrap();
    client.wait_for("key 16 released").await;
    assert!(!client.printed("keyboard-leave"), "the click took no focus");
    assert_eq!(osk(&isle).await["session"]["word"], "q");
}

#[tokio::test(flavor = "multi_thread")]
async fn command_latched_on_the_panel_is_translated_as_the_mac_keyboards() {
    let mut isle = Isle::start("osk-cmd").await;
    let client = isle.client("isle.test.Osk", "3366ff");
    client.wait_for("keyboard-enter").await;
    show(&isle).await;
    client.clear();
    click_modifier(&isle, "Command").await;
    wait_until(|| async { osk(&isle).await["session"]["latched"][0] == "Cmd" }).await;
    // c offers accents, so it is typed at once.
    click_char(&isle, 46).await;
    client.wait_for("key 46 released").await;
    assert!(client.printed("key 29 pressed"), "Cmd+C is sent as Ctrl+C");
    assert!(!client.printed("key 125 pressed"), "no Super reaches the app");
    wait_until(|| async { osk(&isle).await["session"]["latched"].as_array().unwrap().is_empty() }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_latch_is_shared_with_sticky_keys_both_ways() {
    let mut isle = Isle::start("osk-sticky").await;
    let client = isle.client("isle.test.Osk", "3366ff");
    client.wait_for("keyboard-enter").await;
    set(&isle, "keyboard.sticky-keys", true).await;
    show(&isle).await;
    let test = isle.test().await;
    test.key(42, true).await.unwrap();
    test.key(42, false).await.unwrap();
    wait_until(|| async { osk(&isle).await["session"]["latched"][0] == "Shift" }).await;
    let shifted = key_at(&isle, "session", "modifier", None, Some("Shift, held")).await;
    assert!(shifted.0 > 0.0, "the panel names Shift held");
    click_modifier(&isle, "Shift, held").await;
    wait_until(|| async { osk(&isle).await["session"]["latched"][0] == "Shift locked" }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn nothing_reflows_under_it() {
    let mut isle = Isle::start("osk-reflow").await;
    let filled = isle.client("isle.test.Filled", "3366ff");
    filled.wait_for("keyboard-enter").await;
    let fill = isle.wait_for_window("isle.test.Filled").await;
    assert!(isle.windows_proxy().await.tile(fill.id, "fill").await.unwrap());
    wait_until(|| async { isle.window(fill.id).await.height > 900 }).await;
    let floating = isle.client("isle.test.Floating", "ff6633");
    floating.wait_for("keyboard-enter").await;
    let float = isle.wait_for_window("isle.test.Floating").await;
    isle.windows_proxy().await.set_box(float.id, 100, 700, 400, 300).await.unwrap();
    wait_until(|| async { isle.window(float.id).await.y >= 690 }).await;
    let (fill_before, float_before) = (isle.window(fill.id).await, isle.window(float.id).await);
    show(&isle).await;
    floating.clear();
    click_char(&isle, 16).await;
    floating.wait_for("key 16 released").await;
    let (fill_after, float_after) = (isle.window(fill.id).await, isle.window(float.id).await);
    assert_eq!((fill_after.y, fill_after.height), (fill_before.y, fill_before.height));
    assert_eq!((float_after.y, float_after.height), (float_before.y, float_before.height));
}

/// The grip's centre, at the strip's leading end.
fn grip(panel: &serde_json::Value) -> (f64, f64) {
    (panel["left"].as_f64().unwrap() + 12.0 + 12.0, panel["top"].as_f64().unwrap() + 12.0 + 16.0)
}

async fn drag(isle: &Isle, from: (f64, f64), to: (f64, f64)) {
    let test = isle.test().await;
    test.pointer_to(from.0, from.1).await.unwrap();
    test.button(LEFT, true).await.unwrap();
    test.pointer_to((from.0 + to.0) / 2.0, (from.1 + to.1) / 2.0).await.unwrap();
    test.pointer_to(to.0, to.1).await.unwrap();
    test.button(LEFT, false).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_grip_or_a_gap_drags_it_and_its_place_is_kept() {
    let isle = Isle::start("osk-drag").await;
    show(&isle).await;
    let panel = osk(&isle).await["session"].clone();
    let (left, top) = (panel["left"].as_f64().unwrap(), panel["top"].as_f64().unwrap());
    let (w, h) = (panel["width"].as_f64().unwrap(), panel["height"].as_f64().unwrap());
    assert_eq!((left, top), ((1920.0 - w) / 2.0, 1080.0 - h - 24.0), "bottom centre");
    assert_eq!(panel["solid"], false, "glass");
    let from = grip(&panel);
    drag(&isle, from, (from.0 - 300.0, from.1 - 200.0)).await;
    wait_until(|| async { osk(&isle).await["session"]["left"].as_f64() == Some(left - 300.0) }).await;
    assert_eq!(osk(&isle).await["session"]["top"].as_f64(), Some(top - 200.0));
    let file = isle.dir.join("state/isle/keyboard.json");
    wait_until(|| async { std::fs::read_to_string(&file).is_ok_and(|s| s.contains("-300") && s.contains("-200")) }).await;
    // The padding under the keys drags it too, and it stops at the screen's edge.
    let gap = (left - 300.0 + w / 2.0, top - 200.0 + h - 4.0);
    drag(&isle, gap, (gap.0 - 5000.0, gap.1 + 5000.0)).await;
    wait_until(|| async { osk(&isle).await["session"]["left"].as_f64() == Some(0.0) }).await;
    assert_eq!(osk(&isle).await["session"]["top"].as_f64(), Some(1080.0 - h));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_kept_place_comes_back_at_start() {
    let isle = Isle::start_prepared("osk-kept", "keyboard {\n    on-screen-keyboard #true\n}\n", |dir| {
        std::fs::create_dir_all(dir.join("state/isle")).unwrap();
        std::fs::write(dir.join("state/isle/keyboard.json"), r#"{"version":1,"data":{"x":-200,"y":-100}}"#).unwrap();
    })
    .await;
    wait_until(|| async { osk(&isle).await["session"]["open"] == true }).await;
    let panel = osk(&isle).await["session"].clone();
    let (w, h) = (panel["width"].as_f64().unwrap(), panel["height"].as_f64().unwrap());
    assert_eq!(panel["left"].as_f64(), Some((1920.0 - w) / 2.0 - 200.0));
    assert_eq!(panel["top"].as_f64(), Some(1080.0 - h - 24.0 - 100.0));
}

#[tokio::test(flavor = "multi_thread")]
async fn dragged_onto_another_screen_it_moves_there() {
    let isle = Isle::start("osk-screens").await;
    isle.test().await.add_output("HEADLESS-2", "Isle", "Headless", "2", 1280, 720).await.unwrap();
    show(&isle).await;
    let panel = osk(&isle).await["session"].clone();
    assert_eq!(panel["output"], "HEADLESS-1");
    let from = grip(&panel);
    drag(&isle, from, (2100.0, 300.0)).await;
    wait_until(|| async { osk(&isle).await["session"]["output"] == "HEADLESS-2" }).await;
    let panel = osk(&isle).await["session"].clone();
    let (left, top) = (panel["left"].as_f64().unwrap(), panel["top"].as_f64().unwrap());
    let w = panel["width"].as_f64().unwrap();
    assert!(left >= 1920.0 && left + w <= 1920.0 + 1280.0, "{panel}");
    assert!((left + 24.0 - 2100.0).abs() < 1.0 && (top + 28.0 - 300.0).abs() < 1.0, "the grip under the pointer: {panel}");
}

#[tokio::test(flavor = "multi_thread")]
async fn with_nothing_focused_the_strip_says_so() {
    let isle = Isle::start("osk-nothing").await;
    show(&isle).await;
    wait_until(|| async { osk(&isle).await["session"]["note"] == "Nothing to type into" }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn locking_hides_the_session_keyboard_and_the_locks_own_types_into_the_field() {
    let mut isle = Isle::start("osk-lock").await;
    let client = isle.client("isle.test.Osk", "3366ff");
    client.wait_for("keyboard-enter").await;
    set(&isle, "keyboard.keyboard-on-lock-screen", true).await;
    show(&isle).await;
    SessionProxy::new(&isle.bus).await.unwrap().lock().await.unwrap();
    let status = || async {
        serde_json::from_str::<serde_json::Value>(&isle.test().await.lock_status().await.unwrap()).unwrap()
    };
    wait_until(|| async { status().await["locked"] == true }).await;
    wait_until(|| async { osk(&isle).await["session"]["open"] == false }).await;
    isle.test().await.lock_osk(true).await.unwrap();
    wait_until(|| async { osk(&isle).await["lock"]["open"] == true }).await;
    let at = key_at(&isle, "lock", "char", Some(30), None).await;
    click(&isle, at).await;
    let at = key_at(&isle, "lock", "char", Some(16), None).await;
    click(&isle, at).await;
    wait_until(|| async { status().await["dots"] == 2 }).await;
    assert!(osk(&isle).await["lock"]["suggestions"].as_array().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn spotlight_stays_open_while_the_panel_types_into_it() {
    let mut isle = Isle::start("osk-spotlight").await;
    let client = isle.client("isle.test.Osk", "3366ff");
    client.wait_for("keyboard-enter").await;
    show(&isle).await;
    let shell = isle_ipc::shell::ShellProxy::new(&isle.bus).await.unwrap();
    assert!(shell.spotlight("open").await.unwrap());
    let spotlight = || async {
        serde_json::from_str::<serde_json::Value>(&isle.test().await.spotlight().await.unwrap()).unwrap()
    };
    wait_until(|| async { spotlight().await["open"] == true }).await;
    click_char(&isle, 16).await;
    click_char(&isle, 17).await;
    wait_until(|| async { spotlight().await["text"] == "qw" }).await;
    assert_eq!(spotlight().await["open"], true, "a click on the panel is no click outside");
}

#[tokio::test(flavor = "multi_thread")]
async fn holding_a_letter_types_it_and_offers_its_accents() {
    let mut isle = Isle::start("osk-accents").await;
    let client = isle.client("isle.test.Osk", "3366ff");
    client.wait_for("keyboard-enter").await;
    show(&isle).await;
    client.clear();
    let at = key_at(&isle, "session", "char", Some(18), None).await;
    let test = isle.test().await;
    test.pointer_to(at.0, at.1).await.unwrap();
    test.button(LEFT, true).await.unwrap();
    client.wait_for("key 18 released").await;
    wait_until(|| async { osk(&isle).await["session"]["accents"][1] == "é" }).await;
    assert_eq!(client.lines_with("key 18 pressed").len(), 1, "typed once, not repeated");
    // The press is still held: the cells follow the pointer without a click.
    let cell = osk(&isle).await["session"]["accent_cells"][1].clone();
    test.pointer_to(cell[0].as_f64().unwrap(), cell[1].as_f64().unwrap()).await.unwrap();
    wait_until(|| async { osk(&isle).await["session"]["accent_hover"] == 1 }).await;
    test.button(LEFT, false).await.unwrap();
    wait_until(|| async { osk(&isle).await["session"]["accents"].is_null() }).await;
    client.wait_for("sym eacute released").await;
    assert!(client.printed("key 14 pressed"), "the e is taken back");
    assert_eq!(osk(&isle).await["session"]["word"], "é");
}

#[tokio::test(flavor = "multi_thread")]
async fn suggestions_complete_the_word_and_type_it_with_a_space() {
    let mut isle = Isle::start_env(
        "osk-words",
        "",
        |dir| {
            std::fs::create_dir_all(dir.join("words")).unwrap();
            std::fs::write(dir.join("words/en.txt"), "the\nkey\nkeyboard\nkeep\n").unwrap();
        },
        |dir| vec![("ISLE_WORDS_DIR".into(), dir.join("words").to_string_lossy().into_owned())],
    )
    .await;
    let client = isle.client("isle.test.Osk", "3366ff");
    client.wait_for("keyboard-enter").await;
    show(&isle).await;
    // k has no accents; e does, and is typed at once.
    click_char(&isle, 37).await;
    click_char(&isle, 18).await;
    wait_until(|| async { osk(&isle).await["session"]["suggestions"][1] == "key" }).await;
    client.clear();
    let mut sent = osk(&isle).await;
    assert_eq!(sent["session"]["suggestions"], serde_json::json!(["keyboard", "key", "keep"]));
    // The strip's middle slot lies over the space bar.
    let space = key_at(&isle, "session", "named", Some(57), None).await;
    let top = sent["session"]["top"].as_f64().unwrap();
    click(&isle, (space.0, top + 12.0 + 16.0)).await;
    client.wait_for("key 57 released").await;
    assert_eq!(client.lines_with("key 14 pressed").len(), 2, "the two letters typed are deleted");
    assert!(client.printed("key 21 pressed"), "y of key");
    sent = osk(&isle).await;
    assert_eq!(sent["session"]["word"], "");
}

#[tokio::test(flavor = "multi_thread")]
async fn option_command_f5_shows_and_hides_it() {
    let isle = Isle::start("osk-chord").await;
    isle.chord(&[56, 125, 63]).await;
    wait_until(|| async { osk(&isle).await["session"]["open"] == true }).await;
    isle.chord(&[56, 125, 63]).await;
    wait_until(|| async { osk(&isle).await["session"].is_null() }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn it_shows_at_start_when_the_setting_is_on() {
    let isle = Isle::start_with("osk-start", "keyboard {\n    on-screen-keyboard #true\n}\n").await;
    wait_until(|| async { osk(&isle).await["session"]["open"] == true }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_password_field_gets_no_suggestions() {
    let mut isle = Isle::start_env(
        "osk-password",
        "",
        |dir| {
            std::fs::create_dir_all(dir.join("words")).unwrap();
            std::fs::write(dir.join("words/en.txt"), "the\nkey\nkeyboard\nkeep\n").unwrap();
        },
        |dir| vec![("ISLE_WORDS_DIR".into(), dir.join("words").to_string_lossy().into_owned())],
    )
    .await;
    let client = isle.client("isle.test.Osk", "3366ff");
    client.wait_for("keyboard-enter").await;
    client.send("text-field password");
    refocus(&mut isle, "isle.test.Osk").await;
    show(&isle).await;
    client.wait_for("text-input enter").await;
    click_char(&isle, 37).await;
    wait_until(|| async { osk(&isle).await["session"]["word"] == "k" }).await;
    assert!(osk(&isle).await["session"]["suggestions"].as_array().unwrap().is_empty());
    // Focused again, the field enters again and says it is plain text.
    client.send("text-field normal");
    refocus(&mut isle, "isle.test.Osk").await;
    wait_until(|| async { client.lines_with("text-input enter").len() >= 2 }).await;
    click_char(&isle, 37).await;
    wait_until(|| async { osk(&isle).await["session"]["suggestions"][1] == "key" }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_field_turned_password_without_enabling_again_gets_no_suggestions() {
    let mut isle = Isle::start_env(
        "osk-switch",
        "",
        |dir| {
            std::fs::create_dir_all(dir.join("words")).unwrap();
            std::fs::write(dir.join("words/en.txt"), "the\nkey\nkeyboard\nkeep\n").unwrap();
        },
        |dir| vec![("ISLE_WORDS_DIR".into(), dir.join("words").to_string_lossy().into_owned())],
    )
    .await;
    let client = isle.client("isle.test.Osk", "3366ff");
    client.wait_for("keyboard-enter").await;
    client.send("text-field normal");
    refocus(&mut isle, "isle.test.Osk").await;
    show(&isle).await;
    client.wait_for("text-input enter").await;
    click_char(&isle, 37).await;
    wait_until(|| async { osk(&isle).await["session"]["suggestions"][1] == "key" }).await;
    // Qt moves focus to a password field in the same window with no new enable.
    client.send("text-field-switch password");
    client.wait_for("text-input switched").await;
    wait_until(|| async { osk(&isle).await["session"]["suggestions"].as_array().unwrap().is_empty() })
        .await;
    click_char(&isle, 37).await;
    wait_until(|| async { osk(&isle).await["session"]["word"] == "k" }).await;
    assert!(osk(&isle).await["session"]["suggestions"].as_array().unwrap().is_empty());
    client.send("text-field-switch normal");
    wait_until(|| async { client.lines_with("text-input switched").len() >= 2 }).await;
    click_char(&isle, 37).await;
    wait_until(|| async { osk(&isle).await["session"]["suggestions"][1] == "key" }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn command_reaches_an_isle_app_as_super() {
    let mut isle = Isle::start("osk-own-app").await;
    let client = isle.client("io.github.alexparlett.Isle.Test", "3366ff");
    client.wait_for("keyboard-enter").await;
    show(&isle).await;
    client.clear();
    click_modifier(&isle, "Command").await;
    click_char(&isle, 46).await;
    client.wait_for("key 46 released").await;
    assert!(client.printed("key 125 pressed"), "an Isle app takes ⌘ untranslated");
    assert!(!client.printed("key 29 pressed"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_full_screen_window_is_covered_keeps_its_size_and_turns_the_panel_solid() {
    let mut isle = Isle::start("osk-fullscreen").await;
    let client = isle.client("isle.test.Osk", "3366ff");
    client.wait_for("keyboard-enter").await;
    let window = isle.wait_for_window("isle.test.Osk").await;
    client.send("fullscreen");
    wait_until(|| async { isle.window(window.id).await.height == 1080 }).await;
    show(&isle).await;
    wait_until(|| async { osk(&isle).await["session"]["solid"] == true }).await;
    client.clear();
    click_char(&isle, 16).await;
    client.wait_for("key 16 released").await;
    assert_eq!(isle.window(window.id).await.height, 1080);
}

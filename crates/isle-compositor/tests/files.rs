//! Files in a headless Isle: its window at home, FileManager1's reveal, one instance. Needs
//! `--features test-hooks` and `isle-files` built.
#![cfg(feature = "test-hooks")]

use std::path::PathBuf;

mod common;

use common::{Client, Isle, keys::*, wait_until};

const APP: &str = "io.github.alexparlett.Isle.Files";

fn files_bin() -> Option<String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/debug/isle-files");
    path.exists().then(|| path.to_string_lossy().into_owned())
}

fn write_png(path: &std::path::Path, w: u32, h: u32, rgb: [u8; 3]) {
    let file = std::fs::File::create(path).unwrap();
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().unwrap();
    let data: Vec<u8> = (0..w * h).flat_map(|_| rgb).collect();
    writer.write_image_data(&data).unwrap();
}

/// A home with folders and files, and Files started in it as an Isle session starts apps.
fn start_files(isle: &mut Isle, bin: &str, args: &[&str]) -> (Client, PathBuf) {
    let home = isle.dir.join("files-home");
    for dir in ["Documents", "Downloads", "Development/isle", "Pictures"] {
        std::fs::create_dir_all(home.join(dir)).unwrap();
    }
    for (name, body) in [("notes.md", "# Notes\n"), ("todo.txt", "milk\n"), (".hidden", "")] {
        std::fs::write(home.join(name), body).unwrap();
    }
    std::fs::write(home.join("Development/isle/Cargo.toml"), "[workspace]\n").unwrap();
    write_png(&home.join("Pictures/red.png"), 400, 300, [220, 40, 40]);
    std::fs::write(home.join("Downloads/blob.bin"), [0u8, 159, 146, 150, 1, 2, 3]).unwrap();
    write_png(&home.join("Pictures/tall.png"), 100, 300, [40, 160, 60]);
    let env = |k: &str, v: &std::path::Path| format!("{k}={}", v.display());
    let vars = [
        "XDG_CURRENT_DESKTOP=Isle".to_owned(),
        env("HOME", &home),
        env("XDG_CONFIG_HOME", &home.join(".config")),
        env("XDG_STATE_HOME", &isle.dir.join("files-state")),
        env("XDG_DATA_HOME", &home.join(".local/share")),
        env("XDG_CACHE_HOME", &home.join(".cache")),
    ];
    let mut all: Vec<&str> = vars.iter().map(String::as_str).collect();
    all.push(bin);
    all.extend_from_slice(args);
    (isle.spawn_logged("env", &all), home)
}

#[tokio::test(flavor = "multi_thread")]
async fn files_opens_home_and_reveals_through_file_manager1() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-window").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    isle.keep_shot("files-home").await;

    // Show in folder from another app: a tab in the window with the item selected.
    let uri = format!("file://{}", home.join("Development/isle/Cargo.toml").display());
    let reply = isle
        .bus
        .call_method(
            Some("org.freedesktop.FileManager1"),
            "/org/freedesktop/FileManager1",
            Some("org.freedesktop.FileManager1"),
            "ShowItems",
            &(vec![uri.as_str()], ""),
        )
        .await;
    assert!(reply.is_ok(), "{reply:?}");
    app.wait_for_part("show-items").await;
    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    isle.keep_shot("files-revealed").await;
    let windows: Vec<_> = isle.windows().await.into_iter().filter(|w| w.app_id == APP).collect();
    assert_eq!(windows.len(), 1, "a reveal is a tab, not a window");

    // A second launch hands its folder to the running Files.
    let (second, _) = start_files(&mut isle, &bin, &[home.join("Pictures").to_str().unwrap()]);
    wait_until(|| async { second.exited() }).await;
    app.wait_for_part("Pictures").await;
}

// evdev's codes for the keys these chords use.
const KEY_1: u32 = 2;
const KEY_3: u32 = 4;
const KEY_P: u32 = 25;
const KEY_SLASH: u32 = 53;
const DOWN: u32 = 108;

#[tokio::test(flavor = "multi_thread")]
async fn the_three_views_the_preview_and_the_status_bar() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-views").await;
    let (app, _home) = start_files(&mut isle, &bin, &[]);
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    let settle = || tokio::time::sleep(std::time::Duration::from_millis(500));
    settle().await;

    // The first item selected, the preview and the status bar on, then each view.
    isle.chord(&[DOWN]).await;
    isle.chord(&[SUPER, SHIFT, KEY_P]).await;
    isle.chord(&[SUPER, KEY_SLASH]).await;
    settle().await;
    isle.keep_shot("files-list").await;
    isle.chord(&[SUPER, KEY_1]).await;
    app.wait_for_part("id=\"as-icons\"").await;
    settle().await;
    isle.keep_shot("files-icons").await;
    isle.chord(&[SUPER, KEY_3]).await;
    app.wait_for_part("id=\"as-columns\"").await;
    settle().await;
    isle.keep_shot("files-columns").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn pictures_show_their_thumbnails_in_icons() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-thumbnails").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    let uri = format!("file://{}", home.join("Pictures").display());
    isle.bus
        .call_method(
            Some("org.freedesktop.FileManager1"),
            "/org/freedesktop/FileManager1",
            Some("org.freedesktop.FileManager1"),
            "ShowFolders",
            &(vec![uri.as_str()], ""),
        )
        .await
        .unwrap();
    app.wait_for_part("show-folders").await;
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    isle.chord(&[SUPER, KEY_1]).await;
    app.wait_for_part("id=\"as-icons\"").await;
    // The helper writes the shared cache; the cell draws what it wrote.
    // Icons at 64 points are drawn from the 128 pixel thumbnails.
    let thumb_dir = home.join(".cache/thumbnails/normal");
    wait_until(|| async { std::fs::read_dir(&thumb_dir).map(|d| d.count() >= 2).unwrap_or(false) }).await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let shot = isle.keep_shot("files-thumbnails").await;
    let w = isle.wait_for_window(APP).await;
    let mut red = false;
    for y in (w.y.max(0) as usize)..(w.y as usize + 300) {
        for x in (w.x as usize + 220)..(w.x as usize + 700) {
            let [r, g, b] = shot.at(x, y);
            if r > 200 && g < 60 && b < 60 {
                red = true;
            }
        }
    }
    assert!(red, "the red picture is drawn as itself");
}

const BACKSPACE: u32 = 14;
const KEY_Z: u32 = 44;
const KEY_D: u32 = 32;

async fn reveal(isle: &Isle, app: &Client, path: &std::path::Path) {
    let uri = format!("file://{}", path.display());
    isle.bus
        .call_method(
            Some("org.freedesktop.FileManager1"),
            "/org/freedesktop/FileManager1",
            Some("org.freedesktop.FileManager1"),
            "ShowItems",
            &(vec![uri.as_str()], ""),
        )
        .await
        .unwrap();
    app.wait_for_part("show-items").await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn move_to_trash_undo_and_duplicate() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-jobs").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    let todo = home.join("todo.txt");
    reveal(&isle, &app, &todo).await;

    isle.chord(&[SUPER, BACKSPACE]).await;
    app.wait_for_part("id=\"move-to-trash\"").await;
    let trashed = home.join(".local/share/Trash/files/todo.txt");
    wait_until(|| async { trashed.exists() && !todo.exists() }).await;
    assert!(home.join(".local/share/Trash/info/todo.txt.trashinfo").exists(), "its info written");

    isle.chord(&[SUPER, KEY_Z]).await;
    app.wait_for_part("id=\"undo\"").await;
    wait_until(|| async { todo.exists() && !trashed.exists() }).await;

    reveal(&isle, &app, &todo).await;
    isle.chord(&[SUPER, KEY_D]).await;
    wait_until(|| async { home.join("todo copy.txt").exists() }).await;
    isle.keep_shot("files-after-jobs").await;
}

const ENTER: u32 = 28;
const KEY_C: u32 = 46;
const CAPS_LOCK: u32 = 58;
const KEY_V: u32 = 47;
const KEY_O: u32 = 24;

/// Types lower-case letters, digits' row and dots by their evdev codes.
async fn type_text(isle: &Isle, text: &str) {
    for c in text.chars() {
        let code = match c {
            'a' => 30, 'b' => 48, 'c' => 46, 'd' => 32, 'e' => 18, 'f' => 33, 'g' => 34, 'h' => 35,
            'i' => 23, 'j' => 36, 'k' => 37, 'l' => 38, 'm' => 50, 'n' => 49, 'o' => 24, 'p' => 25,
            'q' => 16, 'r' => 19, 's' => 31, 't' => 20, 'u' => 22, 'v' => 47, 'w' => 17, 'x' => 45,
            'y' => 21, 'z' => 44, '.' => 52, _ => continue,
        };
        isle.chord(&[code]).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn rename_in_place_copy_paste_and_drag_onto_a_folder() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-rename").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    let w = isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;

    // A drag from todo.txt's row onto Downloads' moves it there: Home's rows are Development,
    // Documents, Downloads, Pictures, notes.md, todo.txt under a 52 point toolbar and a 24
    // point header.
    let row = |i: f64| (w.x as f64 + 400., w.y as f64 + 52. + 24. + 28. * i + 14.);
    let test = isle.test().await;
    let (from, to) = (row(5.), row(2.));
    test.pointer_to(from.0, from.1).await.unwrap();
    test.button(272, true).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    for step in 1..=8 {
        let f = step as f64 / 8.;
        test.pointer_to(from.0, from.1 + (to.1 - from.1) * f).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(40)).await;
    }
    isle.keep_shot("files-dragging").await;
    test.button(272, false).await.unwrap();
    wait_until(|| async { home.join("Downloads/todo.txt").exists() && !home.join("todo.txt").exists() }).await;

    // Return opens the name with the extension left out; typing keeps it.
    reveal(&isle, &app, &home.join("notes.md")).await;
    isle.chord(&[ENTER]).await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    type_text(&isle, "ideas").await;
    isle.keep_shot("files-renaming").await;
    isle.chord(&[ENTER]).await;
    wait_until(|| async { home.join("ideas.md").exists() && !home.join("notes.md").exists() }).await;

    // ⌘C, Documents, ⌘V: a copy.
    reveal(&isle, &app, &home.join("ideas.md")).await;
    isle.chord(&[SUPER, KEY_C]).await;
    isle.chord(&[SUPER, SHIFT, KEY_O]).await;
    app.wait_for_part("id=\"go-documents\"").await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    isle.chord(&[SUPER, KEY_V]).await;
    wait_until(|| async { home.join("Documents/ideas.md").exists() && home.join("ideas.md").exists() }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_installed_appimage_runs_its_app() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-appimage").await;
    let home = isle.dir.join("files-home");
    let image = home.join("Applications/Tool.AppImage");
    std::fs::create_dir_all(image.parent().unwrap()).unwrap();
    std::fs::write(&image, b"\x7fELF").unwrap();
    let entries = home.join(".local/share/applications");
    std::fs::create_dir_all(&entries).unwrap();
    std::fs::write(
        entries.join("isle-appimage-tool.desktop"),
        format!("[Desktop Entry]\nType=Application\nName=Tool\nExec=\"{0}\"\nX-Isle-AppImage={0}\n", image.display()),
    )
    .unwrap();
    let (app, _) = start_files(&mut isle, &bin, &[]);
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    reveal(&isle, &app, &image).await;
    isle.chord(&[SUPER, KEY_O]).await;
    app.wait_for_part("opening app=\"isle-appimage-tool\" files=0").await;
    assert!(app.lines_with("open with path=").is_empty(), "an installed AppImage never asks with Open With");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_file_nothing_opens_asks_in_open_with() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-open-with").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    reveal(&isle, &app, &home.join("Downloads/blob.bin")).await;
    isle.chord(&[SUPER, KEY_O]).await;
    app.wait_for_part("open with path=").await;
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    isle.keep_shot("files-open-with").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_plugged_stick_is_listed_mounted_by_a_click_and_ejected() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-volumes").await;
    let udisks = isle_fakes::udisks::UDisks::start(&isle.system_address()).await.unwrap();
    udisks.plug("STICK").await.unwrap();
    let (app, _home) = start_files(&mut isle, &bin, &[]);
    let w = isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    isle.keep_shot("files-stick").await;

    // Locations: the computer, then the stick, under Recents and four Favourites.
    let y = w.y as f64 + 52. + 8. + 28. + 12. + 24. + 4. * 28. + 12. + 24. + 28. + 14.;
    let test = isle.test().await;
    test.pointer_to(w.x as f64 + 100., y).await.unwrap();
    test.button(272, true).await.unwrap();
    test.button(272, false).await.unwrap();
    wait_until(|| async { udisks.mounted("STICK").await }).await;
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    isle.keep_shot("files-stick-mounted").await;

    // Its Eject button at the row's trailing end.
    test.pointer_to(w.x as f64 + 220. - 8. - 8. - 10., y).await.unwrap();
    test.button(272, true).await.unwrap();
    test.button(272, false).await.unwrap();
    wait_until(|| async { !udisks.mounted("STICK").await }).await;
}

const KEY_F: u32 = 33;
const ESC: u32 = 1;

#[tokio::test(flavor = "multi_thread")]
async fn search_filters_as_typed_walks_on_return_and_takes_spotlights_query() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-search").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    std::fs::write(home.join("Development/isle/notebook.txt"), "the island\n").unwrap();
    std::fs::create_dir_all(home.join("Development/isle/target")).unwrap();
    std::fs::write(home.join("Development/isle/target/notes.o"), "").unwrap();
    std::fs::write(home.join("Development/isle/.gitignore"), "target\n").unwrap();
    let w = isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;

    // ⌘F and typing filter home at once; Return walks everything under it, the ignored
    // folder left out.
    isle.chord(&[SUPER, KEY_F]).await;
    app.wait_for_part("id=\"find\"").await;
    type_text(&isle, "note").await;
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    isle.keep_shot("files-search-filter").await;
    isle.chord(&[ENTER]).await;
    app.wait_for_part("searched found=2").await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    isle.keep_shot("files-search-walk").await;
    isle.chord(&[ESC]).await;

    // Spotlight's Show all in Files: a tab searching home.
    let path = "/io/github/alexparlett/Isle/Files";
    let params = [zbus::zvariant::Value::from("isle"), zbus::zvariant::Value::from("")];
    let reply = isle
        .bus
        .call_method(
            Some(APP),
            path,
            Some("org.freedesktop.Application"),
            "ActivateAction",
            &("search", &params[..], std::collections::HashMap::<&str, zbus::zvariant::Value>::new()),
        )
        .await;
    assert!(reply.is_ok(), "{reply:?}");
    app.wait_for_part("searched found=1").await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    isle.keep_shot("files-search-spotlight").await;

    // The scope bar's + adds a Kind row, under the tab bar the second tab brought.
    let test = isle.test().await;
    let plus = (w.x as f64 + w.width as f64 - 80., w.y as f64 + 52. + 30. + 18.);
    test.pointer_to(plus.0, plus.1).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    test.button(272, true).await.unwrap();
    test.button(272, false).await.unwrap();
    app.wait_for_part("searched found=1").await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    isle.keep_shot("files-search-criteria").await;
}

const KEY_I: u32 = 23;

#[tokio::test(flavor = "multi_thread")]
async fn get_info_opens_a_window_per_item_and_from_file_manager1() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-info").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    reveal(&isle, &app, &home.join("Pictures/red.png")).await;
    isle.chord(&[SUPER, KEY_I]).await;
    app.wait_for_part("id=\"get-info\"").await;
    wait_until(|| async { isle.windows().await.iter().filter(|w| w.app_id == APP).count() == 2 }).await;
    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    isle.keep_shot("files-get-info").await;

    let uri = format!("file://{}", home.join("notes.md").display());
    isle.bus
        .call_method(
            Some("org.freedesktop.FileManager1"),
            "/org/freedesktop/FileManager1",
            Some("org.freedesktop.FileManager1"),
            "ShowItemProperties",
            &(vec![uri.as_str()], ""),
        )
        .await
        .unwrap();
    wait_until(|| async { isle.windows().await.iter().filter(|w| w.app_id == APP).count() == 3 }).await;
}

const KEY_COMMA: u32 = 51;

#[tokio::test(flavor = "multi_thread")]
async fn files_settings_open_on_cmd_comma_and_apply_to_the_views() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-settings").await;
    let (app, _home) = start_files(&mut isle, &bin, &[]);
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;

    // Hidden extensions and no Trash row, set as Settings sets them.
    let settings = isle_ipc::settings::SettingsProxy::new(&isle.bus).await.unwrap();
    for key in ["show-extensions", "sidebar.trash"] {
        settings
            .set(&format!("app[{APP}].{key}"), &zbus::zvariant::Value::from(false))
            .await
            .unwrap();
    }
    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    isle.keep_shot("files-settings-applied").await;

    isle.chord(&[SUPER, KEY_COMMA]).await;
    app.wait_for_part("id=\"settings\"").await;
    wait_until(|| async { isle.windows().await.iter().filter(|w| w.app_id == APP).count() == 2 }).await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    isle.keep_shot("files-settings-window").await;
}

/// A FileChooser call as the portal frontend makes it; blocks until the panel answers.
async fn file_chooser(
    frontend: zbus::Connection,
    method: &'static str,
    handle: &'static str,
    options: std::collections::HashMap<String, zbus::zvariant::OwnedValue>,
) -> (u32, std::collections::HashMap<String, zbus::zvariant::OwnedValue>) {
    let reply = frontend
        .call_method(
            Some("org.freedesktop.impl.portal.desktop.isle"),
            "/org/freedesktop/portal/desktop",
            Some("org.freedesktop.impl.portal.FileChooser"),
            method,
            &(zbus::zvariant::ObjectPath::try_from(handle).unwrap(), "isle.test.App", "", "", options),
        )
        .await
        .unwrap();
    reply.body().deserialize().unwrap()
}

fn owned<'a>(v: impl Into<zbus::zvariant::Value<'a>>) -> zbus::zvariant::OwnedValue {
    v.into().try_to_owned().unwrap()
}

fn bytes_of(path: &std::path::Path) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt;
    let mut b = path.as_os_str().as_bytes().to_vec();
    b.push(0);
    b
}

#[tokio::test(flavor = "multi_thread")]
async fn the_portal_hands_open_and_save_to_files_panels() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-panels").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    let frontend = zbus::connection::Builder::address(isle.bus_address().as_str()).unwrap().build().await.unwrap();
    frontend.request_name("org.freedesktop.portal.Desktop").await.unwrap();
    let panels = || async { isle.windows().await.iter().filter(|w| w.app_id == APP).count() };

    // A folder request: Return chooses the folder shown.
    let mut options = std::collections::HashMap::new();
    options.insert("directory".to_owned(), owned(true));
    options.insert("current_folder".to_owned(), owned(bytes_of(&home.join("Pictures"))));
    let asked = tokio::spawn(file_chooser(frontend.clone(), "OpenFile", "/org/freedesktop/portal/desktop/request/1_1/a", options));
    app.wait_for_part("choose").await;
    wait_until(|| async { panels().await == 2 }).await;
    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    isle.keep_shot("files-panel-open").await;
    isle.chord(&[ENTER]).await;
    let (response, results) = asked.await.unwrap();
    assert_eq!(response, 0);
    let uris: Vec<String> = results["uris"].try_clone().unwrap().try_into().unwrap();
    assert!(uris[0].ends_with("/Pictures"), "{uris:?}");
    wait_until(|| async { panels().await == 1 }).await;

    // Save with a name: Return in the name field answers with the path.
    let mut options = std::collections::HashMap::new();
    options.insert("current_name".to_owned(), owned("shot.png"));
    options.insert("current_folder".to_owned(), owned(bytes_of(&home.join("Pictures"))));
    let asked = tokio::spawn(file_chooser(frontend.clone(), "SaveFile", "/org/freedesktop/portal/desktop/request/1_1/b", options));
    wait_until(|| async { panels().await == 2 }).await;
    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    isle.keep_shot("files-panel-save").await;
    isle.chord(&[ENTER]).await;
    let (response, results) = asked.await.unwrap();
    assert_eq!(response, 0);
    let uris: Vec<String> = results["uris"].try_clone().unwrap().try_into().unwrap();
    assert!(uris[0].ends_with("/Pictures/shot.png"), "{uris:?}");

    // Escape cancels.
    let asked = tokio::spawn(file_chooser(frontend.clone(), "OpenFile", "/org/freedesktop/portal/desktop/request/1_1/c", Default::default()));
    wait_until(|| async { panels().await == 2 }).await;
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    isle.chord(&[ESC]).await;
    assert_eq!(asked.await.unwrap().0, 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_panel_is_a_sheet_on_the_asking_window() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-panel-sheet").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    let asking = isle.client("isle.test.Red", "ff0000");
    asking.wait_for("keyboard-enter").await;
    asking.send("export");
    let handle = loop {
        let line = asking.lines.lock().unwrap().iter().find_map(|l| l.strip_prefix("exported ").map(str::to_owned));
        if let Some(handle) = line {
            break handle;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    };
    let parent = isle.wait_for_window("isle.test.Red").await.id;
    isle.windows_proxy().await.set_box(parent, 200, 100, 1400, 860).await.unwrap();
    wait_until(|| async { isle.window(parent).await.width == 1400 }).await;
    let frontend = zbus::connection::Builder::address(isle.bus_address().as_str()).unwrap().build().await.unwrap();
    frontend.request_name("org.freedesktop.portal.Desktop").await.unwrap();

    let mut options = std::collections::HashMap::new();
    options.insert("directory".to_owned(), owned(true));
    options.insert("current_folder".to_owned(), owned(bytes_of(&home.join("Documents"))));
    let parent_handle: &'static str = Box::leak(format!("wayland:{handle}").into_boxed_str());
    let asked = tokio::spawn(async move {
        frontend
            .call_method(
                Some("org.freedesktop.impl.portal.desktop.isle"),
                "/org/freedesktop/portal/desktop",
                Some("org.freedesktop.impl.portal.FileChooser"),
                "OpenFile",
                &(zbus::zvariant::ObjectPath::try_from("/org/freedesktop/portal/desktop/request/1_1/s").unwrap(), "isle.test.Red", parent_handle, "Choose a folder", options),
            )
            .await
            .unwrap()
            .body()
            .deserialize::<(u32, std::collections::HashMap<String, zbus::zvariant::OwnedValue>)>()
            .unwrap()
    });
    let sheet = loop {
        let found = isle.windows().await.into_iter().find(|w| w.app_id == APP && w.parent == parent);
        if let Some(found) = found {
            break found;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    };
    let host = isle.window(parent).await;
    assert!(sheet.x > host.x && sheet.x + sheet.width < host.x + host.width, "{sheet:?} inside {host:?}");
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    isle.keep_shot("files-panel-sheet").await;
    isle.chord(&[ENTER]).await;
    let (response, _) = asked.await.unwrap();
    assert_eq!(response, 0);

    // Asked again, then the asking app goes: the panel answers cancel and goes with it.
    let frontend = zbus::connection::Builder::address(isle.bus_address().as_str()).unwrap().build().await.unwrap();
    frontend.request_name("org.freedesktop.portal.Desktop").await.unwrap();
    let mut options = std::collections::HashMap::new();
    options.insert("directory".to_owned(), owned(true));
    let asked = tokio::spawn(async move {
        frontend
            .call_method(
                Some("org.freedesktop.impl.portal.desktop.isle"),
                "/org/freedesktop/portal/desktop",
                Some("org.freedesktop.impl.portal.FileChooser"),
                "OpenFile",
                &(zbus::zvariant::ObjectPath::try_from("/org/freedesktop/portal/desktop/request/1_1/t").unwrap(), "isle.test.Red", parent_handle, "Choose a folder", options),
            )
            .await
            .unwrap()
            .body()
            .deserialize::<(u32, std::collections::HashMap<String, zbus::zvariant::OwnedValue>)>()
            .unwrap()
    });
    // The first panel is still listed a moment after it answers.
    wait_until(|| async { isle.windows().await.into_iter().any(|w| w.app_id == APP && w.parent == parent && w.id != sheet.id) }).await;
    std::process::Command::new("kill").arg(asking.pid().to_string()).status().unwrap();
    let (response, _) = asked.await.unwrap();
    assert_eq!(response, 1, "cancelled");
    wait_until(|| async { !isle.windows().await.into_iter().any(|w| w.app_id == APP && w.parent == parent) }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_panel_asked_for_by_a_window_already_gone_answers_cancel_and_closes() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-panel-gone-parent").await;
    let (app, _home) = start_files(&mut isle, &bin, &[]);
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    let asking = isle.client("isle.test.Red", "ff0000");
    asking.wait_for("keyboard-enter").await;
    asking.send("export");
    let handle = loop {
        let line = asking.lines.lock().unwrap().iter().find_map(|l| l.strip_prefix("exported ").map(str::to_owned));
        if let Some(handle) = line {
            break handle;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    };
    isle.wait_for_window("isle.test.Red").await;
    std::process::Command::new("kill").arg(asking.pid().to_string()).status().unwrap();
    wait_until(|| async { !isle.windows().await.iter().any(|w| w.app_id == "isle.test.Red") }).await;

    let frontend = zbus::connection::Builder::address(isle.bus_address().as_str()).unwrap().build().await.unwrap();
    frontend.request_name("org.freedesktop.portal.Desktop").await.unwrap();
    let parent_handle = format!("wayland:{handle}");
    let options: std::collections::HashMap<String, zbus::zvariant::OwnedValue> = Default::default();
    let request = zbus::zvariant::ObjectPath::try_from("/org/freedesktop/portal/desktop/request/1_1/g").unwrap();
    let body = (request, "isle.test.Red", parent_handle.as_str(), "Choose for a gone window", options);
    let asked = frontend.call_method(
        Some("org.freedesktop.impl.portal.desktop.isle"),
        "/org/freedesktop/portal/desktop",
        Some("org.freedesktop.impl.portal.FileChooser"),
        "OpenFile",
        &body,
    );
    let reply = tokio::time::timeout(std::time::Duration::from_secs(10), asked).await.expect("the panel answers").unwrap();
    let (response, _) = reply.body().deserialize::<(u32, std::collections::HashMap<String, zbus::zvariant::OwnedValue>)>().unwrap();
    assert_eq!(response, 1, "cancelled");
    wait_until(|| async { !isle.windows().await.iter().any(|w| w.app_id == APP && w.title == "Choose for a gone window") }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_save_panel_with_no_files_window_is_a_collapsed_sheet_not_files_main_window() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    // Files has a remembered place, and is started for panels alone, as D-Bus activation does.
    let place = format!(
        r#"{{"version":1,"data":{{"apps":{{"{APP}":{{"Isle Headless 1":{{"x":200,"y":50,"width":1400,"height":860,"at":1}}}}}}}}}}"#
    );
    let mut isle = Isle::start_prepared("files-save-sheet", "wallpaper {\n    source \"#1c1c1f\"\n}\n", |dir| {
        std::fs::create_dir_all(dir.join("state/isle")).unwrap();
        std::fs::write(dir.join("state/isle/places.json"), place).unwrap();
    })
    .await;
    let (app, home) = start_files(&mut isle, &bin, &["--gapplication-service"]);
    app.wait_for_part("serving FileManager1").await;

    let asking = isle.client("isle.test.Red", "ff0000");
    asking.wait_for("keyboard-enter").await;
    asking.send("export");
    let handle = loop {
        let line = asking.lines.lock().unwrap().iter().find_map(|l| l.strip_prefix("exported ").map(str::to_owned));
        if let Some(handle) = line {
            break handle;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    };
    let parent = isle.wait_for_window("isle.test.Red").await.id;
    isle.windows_proxy().await.set_box(parent, 100, 100, 1200, 800).await.unwrap();
    wait_until(|| async { isle.window(parent).await.width == 1200 }).await;
    let frontend = zbus::connection::Builder::address(isle.bus_address().as_str()).unwrap().build().await.unwrap();
    frontend.request_name("org.freedesktop.portal.Desktop").await.unwrap();
    let mut options = std::collections::HashMap::new();
    options.insert("current_folder".to_owned(), owned(bytes_of(&home.join("Downloads"))));
    options.insert("current_name".to_owned(), owned("setup.exe"));
    let parent_handle: &'static str = Box::leak(format!("wayland:{handle}").into_boxed_str());
    let asked = tokio::spawn(async move {
        frontend
            .call_method(
                Some("org.freedesktop.impl.portal.desktop.isle"),
                "/org/freedesktop/portal/desktop",
                Some("org.freedesktop.impl.portal.FileChooser"),
                "SaveFile",
                &(zbus::zvariant::ObjectPath::try_from("/org/freedesktop/portal/desktop/request/1_1/v").unwrap(), "isle.test.Red", parent_handle, "Save", options),
            )
            .await
            .unwrap()
            .body()
            .deserialize::<(u32, std::collections::HashMap<String, zbus::zvariant::OwnedValue>)>()
            .unwrap()
    });
    wait_until(|| async { isle.windows().await.into_iter().any(|w| w.app_id == APP) }).await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let sheet = isle.windows().await.into_iter().find(|w| w.app_id == APP).unwrap();
    let host = isle.window(parent).await;
    assert_eq!(sheet.parent, parent, "{sheet:?}");
    assert!(sheet.width < 700 && sheet.height < 400, "collapsed Save: {sheet:?}");
    assert!(sheet.x > host.x && sheet.x + sheet.width < host.x + host.width, "{sheet:?} inside {host:?}");
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    isle.keep_shot("files-save-sheet").await;

    // Dragged by its corner, collapsed Save widens and keeps its height.
    let test = isle.test().await;
    let (x, y) = ((sheet.x + sheet.width) as f64 + 2., (sheet.y + sheet.height) as f64 + 2.);
    test.pointer_to(x, y).await.unwrap();
    test.button(272, true).await.unwrap();
    test.pointer_to(x + 60., y + 60.).await.unwrap();
    test.pointer_to(x + 100., y + 100.).await.unwrap();
    test.button(272, false).await.unwrap();
    wait_until(|| async { isle.window(sheet.id).await.width == sheet.width + 100 }).await;
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert_eq!(isle.window(sheet.id).await.height, sheet.height);
    isle.chord(&[ESC]).await;
    let (response, _) = asked.await.unwrap();
    assert_eq!(response, 1, "cancelled");
}

const SPACE: u32 = 57;

#[tokio::test(flavor = "multi_thread")]
async fn quick_look_shows_code_a_pdf_and_a_picture_and_follows_the_selection() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-quick-look").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    std::fs::write(home.join("Development/isle/main.rs"), "fn main() {\n    println!(\"hello\");\n}\n").unwrap();
    std::fs::write(
        home.join("Documents/page.pdf"),
        "%PDF-1.4\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] >> endobj\ntrailer << /Root 1 0 R >>\n%%EOF\n",
    )
    .unwrap();
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    let looks = || async { isle.windows().await.iter().filter(|w| w.app_id == APP && w.title == "Quick Look").count() };

    reveal(&isle, &app, &home.join("Development/isle/main.rs")).await;
    isle.chord(&[SPACE]).await;
    wait_until(|| async { looks().await == 1 }).await;
    tokio::time::sleep(std::time::Duration::from_millis(700)).await;
    isle.keep_shot("files-quick-look-code").await;
    // It floats over the window that opened it, which keeps the keyboard.
    let windows = isle.windows().await;
    let look = windows.iter().find(|w| w.title == "Quick Look").unwrap();
    let browser = windows.iter().find(|w| w.app_id == APP && w.title != "Quick Look").unwrap();
    assert_eq!(look.parent, browser.id);
    assert!(browser.focused && !look.focused, "{browser:?} {look:?}");
    isle.chord(&[ESC]).await;
    wait_until(|| async { looks().await == 0 }).await;

    reveal(&isle, &app, &home.join("Documents/page.pdf")).await;
    isle.chord(&[SUPER, 21]).await;
    wait_until(|| async { looks().await == 1 }).await;
    tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
    isle.keep_shot("files-quick-look-pdf").await;
    isle.chord(&[ESC]).await;
    wait_until(|| async { looks().await == 0 }).await;

    reveal(&isle, &app, &home.join("Pictures/red.png")).await;
    isle.chord(&[SPACE]).await;
    wait_until(|| async { looks().await == 1 }).await;
    tokio::time::sleep(std::time::Duration::from_millis(700)).await;
    isle.keep_shot("files-quick-look-image").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn spotlights_cmd_y_shows_quick_look_above_it() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start_prepared("files-spotlight-look", "", |dir| {
        let home = dir.join("home");
        std::fs::create_dir_all(home.join("notes")).unwrap();
        std::fs::write(home.join("notes/plan.md"), "# The plan\n\nquarterly numbers\n").unwrap();
    })
    .await;
    let (app, _home) = start_files(&mut isle, &bin, &[]);
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    let spotlight = || async { serde_json::from_str::<serde_json::Value>(&isle.test().await.spotlight().await.unwrap()).unwrap() };

    // / scopes to files.
    isle.chord(&[SUPER, SPACE]).await;
    wait_until(|| async { spotlight().await["open"] == true }).await;
    isle.chord(&[53]).await;
    type_text(&isle, "plan").await;
    wait_until(|| async {
        spotlight().await["lines"].as_array().is_some_and(|l| l.iter().any(|l| l["title"] == "plan.md"))
    })
    .await;
    isle.chord(&[SUPER, 21]).await;
    let looks = || async { isle.windows().await.into_iter().find(|w| w.title == "Quick Look") };
    wait_until(|| async { looks().await.is_some() }).await;
    tokio::time::sleep(std::time::Duration::from_millis(700)).await;
    assert_eq!(spotlight().await["open"], true, "Spotlight stays open behind it");
    assert!(!looks().await.unwrap().focused, "Spotlight keeps the keyboard");
    isle.keep_shot("files-spotlight-quick-look").await;
    isle.chord(&[SUPER, 21]).await;
    wait_until(|| async { looks().await.is_none() }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn markup_draws_an_arrow_and_done_keeps_the_original_in_the_trash() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-markup").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    let shot = home.join("Pictures/tall.png");
    let before = std::fs::read(&shot).unwrap();
    let uri = format!("file://{}", shot.display());
    isle.bus
        .call_method(
            Some(APP),
            "/io/github/alexparlett/Isle/QuickLook1",
            Some("io.github.alexparlett.Isle.QuickLook1"),
            "Show",
            &(vec![uri.as_str()], 0u32, "", (0i32, 0i32, 0i32, 0i32), "markup", ""),
        )
        .await
        .unwrap();
    let look = loop {
        if let Some(w) = isle.windows().await.into_iter().find(|w| w.title == "Quick Look") {
            break w;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    };
    tokio::time::sleep(std::time::Duration::from_millis(800)).await;

    // An arrow across the middle of the picture, in red.
    let (cx, cy) = (look.x as f64 + look.width as f64 / 2., look.y as f64 + look.height as f64 / 2. + 40.);
    let test = isle.test().await;
    test.pointer_to(cx - 60., cy - 100.).await.unwrap();
    test.button(272, true).await.unwrap();
    for step in 1..=10 {
        test.pointer_to(cx - 60. + 12. * step as f64, cy - 100. + 20. * step as f64).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    test.button(272, false).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    isle.keep_shot("files-markup").await;

    // Done, at the tool row's trailing end.
    let done = (look.x as f64 + look.width as f64 - 50., look.y as f64 + 52. + 20.);
    test.pointer_to(done.0, done.1).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    test.button(272, true).await.unwrap();
    test.button(272, false).await.unwrap();
    let trashed = home.join(".local/share/Trash/files/tall.png");
    wait_until(|| async { trashed.exists() }).await;
    assert_eq!(std::fs::read(&trashed).unwrap(), before, "the original is in the Trash");
    assert_ne!(std::fs::read(&shot).unwrap(), before, "the marked-up picture took its place");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_shot_from_the_thumbnail_takes_clicks_after_another_window_is_raised() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-shot-clicks").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    let browser = isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    let uri = format!("file://{}", home.join("Pictures/red.png").display());
    isle.bus
        .call_method(
            Some(APP),
            "/io/github/alexparlett/Isle/QuickLook1",
            Some("io.github.alexparlett.Isle.QuickLook1"),
            "Show",
            &(vec![uri.as_str()], 0u32, "isle:capture-thumbnail", (0i32, 0i32, 0i32, 0i32), "shot", ""),
        )
        .await
        .unwrap();
    let look = loop {
        if let Some(w) = isle.windows().await.into_iter().find(|w| w.title == "Quick Look") {
            break w;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    };
    tokio::time::sleep(std::time::Duration::from_millis(800)).await;

    // The browser raised over it in the stack, as a click on another window does; Quick Look
    // is still drawn over everything, so a click on its top band is its own.
    isle.windows_proxy().await.focus(browser.id).await.unwrap();
    wait_until(|| async { isle.window(browser.id).await.focused }).await;
    let at = (look.x as f64 + look.width as f64 / 2., look.y as f64 + 12.);
    let browser = isle.window(browser.id).await;
    assert!(
        (browser.x as f64..(browser.x + browser.width) as f64).contains(&at.0)
            && (browser.y as f64..(browser.y + browser.height) as f64).contains(&at.1),
        "the browser is under the click"
    );
    let test = isle.test().await;
    test.pointer_to(at.0, at.1).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    test.button(272, true).await.unwrap();
    test.button(272, false).await.unwrap();
    wait_until(|| async { isle.window(look.id).await.focused }).await;
}

fn length_of(path: &std::path::Path) -> f64 {
    let out = std::process::Command::new("ffprobe")
        .args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"])
        .arg(path)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse().unwrap()
}

#[tokio::test(flavor = "multi_thread")]
async fn trim_cuts_a_recording_and_keeps_the_original_in_the_trash() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-trim").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    let clip = home.join("Downloads/clip.mp4");
    let made = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-f", "lavfi", "-i", "testsrc=duration=4:size=320x240:rate=10", "-pix_fmt", "yuv420p"])
        .arg(&clip)
        .status();
    if !made.is_ok_and(|s| s.success()) {
        eprintln!("skipped: no ffmpeg");
        return;
    }
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    let uri = format!("file://{}", clip.display());
    isle.bus
        .call_method(
            Some(APP),
            "/io/github/alexparlett/Isle/QuickLook1",
            Some("io.github.alexparlett.Isle.QuickLook1"),
            "Show",
            &(vec![uri.as_str()], 0u32, "", (0i32, 0i32, 0i32, 0i32), "trim", ""),
        )
        .await
        .unwrap();
    let look = loop {
        if let Some(w) = isle.windows().await.into_iter().find(|w| w.title == "Quick Look") {
            break w;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    };
    tokio::time::sleep(std::time::Duration::from_millis(2500)).await;

    // The start handle from the strip's leading end to its middle.
    let y = look.y as f64 + look.height as f64 - 28.;
    let (left, right) = (look.x as f64 + 60., look.x as f64 + look.width as f64 - 180.);
    let test = isle.test().await;
    test.pointer_to(left + 2., y).await.unwrap();
    test.button(272, true).await.unwrap();
    for step in 1..=10 {
        test.pointer_to(left + 2. + (right - left) / 2. * step as f64 / 10., y).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    test.button(272, false).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    isle.keep_shot("files-trim").await;

    let done = (look.x as f64 + look.width as f64 - 45., y);
    test.pointer_to(done.0, done.1).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    test.button(272, true).await.unwrap();
    test.button(272, false).await.unwrap();
    let trashed = home.join(".local/share/Trash/files/clip.mp4");
    wait_until(|| async { trashed.exists() }).await;
    let kept = length_of(&clip);
    assert!(kept > 1.0 && kept < 3.0, "about half is kept: {kept}");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_files_shortcuts_action_opens_a_search_window() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-find").await;
    let (app, _) = start_files(&mut isle, &bin, &[]);
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    let none: Vec<zbus::zvariant::Value> = Vec::new();
    isle.bus
        .call_method(
            Some(APP),
            "/io/github/alexparlett/Isle/Files",
            Some("org.freedesktop.Application"),
            "ActivateAction",
            &("find", none, std::collections::HashMap::<&str, zbus::zvariant::Value>::new()),
        )
        .await
        .unwrap();
    wait_until(|| async { isle.windows().await.iter().filter(|w| w.app_id == APP).count() == 2 }).await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    isle.keep_shot("files-find").await;
}

const KEY_N: u32 = 49;
const KEY_H: u32 = 35;
const KEY_A: u32 = 30;
const KEY_DOT: u32 = 52;
const KEY_LEFTBRACE: u32 = 26;
const UP: u32 = 103;

/// Presses at `at` with `mods` held, as a person clicks: the keys down first, released after.
async fn click(isle: &Isle, at: (f64, f64), mods: &[u32], times: usize) {
    let test = isle.test().await;
    test.pointer_to(at.0, at.1).await.unwrap();
    for m in mods {
        test.key(*m, true).await.unwrap();
    }
    for _ in 0..times {
        test.button(272, true).await.unwrap();
        test.button(272, false).await.unwrap();
    }
    for m in mods.iter().rev() {
        test.key(*m, false).await.unwrap();
    }
    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
}

/// Home's rows in List: Development, Documents, Downloads, Pictures, notes.md, todo.txt,
/// under a 52 point toolbar and a 24 point header.
fn list_row(w: &isle_ipc::WindowInfo, i: f64) -> (f64, f64) {
    (w.x as f64 + 400., w.y as f64 + 52. + 24. + 28. * i + 14.)
}

#[tokio::test(flavor = "multi_thread")]
async fn cmd_and_shift_clicks_select_several() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-multi").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    let w = isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;

    // notes.md, then ⌘-click todo.txt: both copied.
    click(&isle, list_row(&w, 4.), &[], 1).await;
    click(&isle, list_row(&w, 5.), &[SUPER], 1).await;
    isle.keep_shot("files-cmd-click").await;
    isle.chord(&[SUPER, KEY_C]).await;
    isle.chord(&[SUPER, SHIFT, KEY_O]).await;
    app.wait_for_part("id=\"go-documents\"").await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    isle.chord(&[SUPER, KEY_V]).await;
    wait_until(|| async { home.join("Documents/notes.md").exists() && home.join("Documents/todo.txt").exists() }).await;

    // Back home, Downloads then ⇧-click notes.md: Downloads, Pictures and notes.md.
    isle.chord(&[SUPER, KEY_LEFTBRACE]).await;
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    click(&isle, list_row(&w, 2.), &[], 1).await;
    click(&isle, list_row(&w, 4.), &[SHIFT], 1).await;
    isle.keep_shot("files-shift-click").await;
    isle.chord(&[SUPER, KEY_C]).await;
    isle.chord(&[SUPER, SHIFT, KEY_O]).await;
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    std::fs::remove_file(home.join("Documents/notes.md")).unwrap();
    isle.chord(&[SUPER, KEY_V]).await;
    wait_until(|| async {
        home.join("Documents/Downloads/blob.bin").exists()
            && home.join("Documents/Pictures/red.png").exists()
            && home.join("Documents/notes.md").exists()
    })
    .await;
    assert!(!home.join("Documents/Development").exists(), "the range starts at Downloads");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tab_opened_by_a_click_outlives_its_view() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-tab-scope").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    let w = isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;

    // ⌘-double-click Development: a tab made in List's handler. Icons unmounts List; going
    // up and making a folder use the tab after.
    click(&isle, list_row(&w, 0.), &[SUPER], 2).await;
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    isle.keep_shot("files-tab-opened").await;
    isle.chord(&[SUPER, KEY_1]).await;
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    isle.chord(&[SUPER, UP]).await;
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    isle.keep_shot("files-tab-up").await;
    isle.chord(&[SUPER, SHIFT, KEY_N]).await;
    wait_until(|| async { home.join("untitled folder").exists() }).await;
    assert!(!app.exited(), "Files is still running");
    assert!(!app.printed_part("panicked"), "no panic");
}

#[tokio::test(flavor = "multi_thread")]
async fn columns_move_the_tab_and_back_follows() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-columns").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    let w = isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    isle.chord(&[SUPER, KEY_3]).await;
    app.wait_for_part("id=\"as-columns\"").await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;

    // Development chosen in the first column is the tab's folder; isle chosen in the next
    // is, still in Columns. New Folder makes its folder in each.
    let column_row = |i: f64| (w.x as f64 + 220. + 120., w.y as f64 + 52. + 4. + 28. * i + 14.);
    click(&isle, column_row(0.), &[], 1).await;
    click(&isle, (column_row(0.).0 + 240., column_row(0.).1), &[], 1).await;
    isle.keep_shot("files-columns-chosen").await;
    isle.chord(&[SUPER, SHIFT, KEY_N]).await;
    wait_until(|| async { home.join("Development/isle/untitled folder").exists() }).await;

    // Back walks the choices: Development, then Home.
    isle.chord(&[ESC]).await;
    isle.chord(&[SUPER, KEY_LEFTBRACE]).await;
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    isle.chord(&[SUPER, SHIFT, KEY_N]).await;
    wait_until(|| async { home.join("Development/untitled folder").exists() }).await;
    isle.chord(&[ESC]).await;
    isle.chord(&[SUPER, KEY_LEFTBRACE]).await;
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    isle.chord(&[SUPER, SHIFT, KEY_N]).await;
    wait_until(|| async { home.join("untitled folder").exists() }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn columns_preview_takes_the_room_the_columns_leave() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-columns-preview").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    reveal(&isle, &app, &home.join("Pictures/red.png")).await;
    isle.chord(&[SUPER, KEY_3]).await;
    app.wait_for_part("id=\"as-columns\"").await;
    isle.chord(&[SUPER, SHIFT, KEY_P]).await;
    app.wait_for_part("id=\"toggle-preview\"").await;
    let thumb_dir = home.join(".cache/thumbnails");
    wait_until(|| async { std::fs::read_dir(thumb_dir.join("large")).or_else(|_| std::fs::read_dir(thumb_dir.join("x-large"))).map(|d| d.count() >= 1).unwrap_or(false) }).await;
    tokio::time::sleep(std::time::Duration::from_millis(800)).await;
    let shot = isle.keep_shot("files-columns-preview").await;
    let w = isle.wait_for_window(APP).await;

    // The red picture: wider than the inspector's 228, and centred in the room right of the
    // one column, not in a column of the inspector's width beside it.
    let (mut left, mut right) = (usize::MAX, 0);
    for y in (w.y.max(0) as usize)..((w.y + w.height) as usize).min(shot.height) {
        for x in (w.x.max(0) as usize)..((w.x + w.width) as usize).min(shot.width) {
            let [r, g, b] = shot.at(x, y);
            if r > 200 && g < 60 && b < 60 {
                left = left.min(x);
                right = right.max(x);
            }
        }
    }
    assert!(right > left && right - left > 240, "the picture fills the preview column: {left}..{right}");
    let edge = (w.x + w.width) as usize;
    let centre = (left + right) / 2;
    assert!(edge - centre < 600, "the preview column fills to the window's edge: picture centred at {centre}, window ends {edge}");

    // A text file shows its first lines on a page; a file with nothing to show keeps its icon
    // at the hero size however wide the column.
    let json = (0..40).map(|i| format!("  \"key{i}\": [{i}, true, \"value\"],\n")).collect::<String>();
    std::fs::write(home.join("Pictures/data.json"), format!("{{\n{json}  \"end\": null\n}}\n")).unwrap();
    reveal(&isle, &app, &home.join("Pictures/data.json")).await;
    let shot = isle.keep_shot("files-columns-preview-text").await;
    let w = isle.wait_for_window(APP).await;
    // Highlighted runs are coloured, which nothing else in the dark window is.
    let coloured = (w.y.max(0) as usize..((w.y + w.height) as usize).min(shot.height))
        .flat_map(|y| (w.x.max(0) as usize + 480..((w.x + w.width) as usize).min(shot.width)).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            let [r, g, b] = shot.at(x, y);
            r.max(g).max(b) as i32 - r.min(g).min(b) as i32 > 60
        })
        .count();
    assert!(coloured > 200, "the JSON's highlighted lines are drawn: {coloured} coloured pixels");

    // A PDF shows its first page, white, which nothing else in the dark window is.
    std::fs::write(
        home.join("Pictures/page.pdf"),
        "%PDF-1.4\n1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 595 842] >> endobj\ntrailer << /Root 1 0 R >>\n%%EOF\n",
    )
    .unwrap();
    reveal(&isle, &app, &home.join("Pictures/page.pdf")).await;
    let pdf = home.join(".cache/thumbnails");
    wait_until(|| async { std::fs::read_dir(pdf.join("x-large")).or_else(|_| std::fs::read_dir(pdf.join("large"))).map(|d| d.count() >= 2).unwrap_or(false) }).await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let shot = isle.keep_shot("files-columns-preview-pdf").await;
    let white = (w.y.max(0) as usize..((w.y + w.height) as usize).min(shot.height))
        .flat_map(|y| (w.x.max(0) as usize + 480..((w.x + w.width) as usize).min(shot.width)).map(move |x| (x, y)))
        .filter(|&(x, y)| shot.at(x, y).iter().all(|&c| c > 240))
        .count();
    assert!(white > 5000, "the PDF's page is drawn: {white} white pixels");

    // An archive lists its names on a page.
    let staged = isle.dir.join("archive-staging");
    std::fs::create_dir_all(staged.join("inside")).unwrap();
    for name in ["alpha.txt", "beta.txt", "gamma.txt"] {
        std::fs::write(staged.join("inside").join(name), name).unwrap();
    }
    let tarred = std::process::Command::new("bsdtar")
        .arg("-czf")
        .arg(home.join("Pictures/bundle.tar.gz"))
        .arg("-C")
        .arg(&staged)
        .arg("inside")
        .status()
        .unwrap();
    assert!(tarred.success());
    reveal(&isle, &app, &home.join("Pictures/bundle.tar.gz")).await;
    isle.keep_shot("files-columns-preview-archive").await;

    reveal(&isle, &app, &home.join("Downloads/blob.bin")).await;
    isle.keep_shot("files-columns-preview-icon").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn the_preview_plays_a_recording_from_its_still() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-preview-play").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    let clip = home.join("Pictures/clip.mp4");
    let tone = home.join("Pictures/tone.wav");
    let made = std::process::Command::new("ffmpeg")
        .args(["-v", "error", "-f", "lavfi", "-i", "testsrc=duration=6:size=320x240:rate=10", "-pix_fmt", "yuv420p"])
        .arg(&clip)
        .status()
        .is_ok_and(|s| s.success())
        && std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-f", "lavfi", "-i", "sine=duration=3"])
            .arg(&tone)
            .status()
            .is_ok_and(|s| s.success());
    if !made {
        eprintln!("skipped: no ffmpeg");
        return;
    }
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    reveal(&isle, &app, &clip).await;
    isle.chord(&[SUPER, KEY_3]).await;
    app.wait_for_part("id=\"as-columns\"").await;
    isle.chord(&[SUPER, SHIFT, KEY_P]).await;
    app.wait_for_part("id=\"toggle-preview\"").await;
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    let w = isle.wait_for_window(APP).await;

    // The still: testsrc's saturated bars, the frame's box found from rows full of them (the
    // accent's Show More is saturated too, but a short run).
    let saturated = |shot: &common::Shot| {
        let (mut l, mut r, mut t, mut b) = (usize::MAX, 0, usize::MAX, 0);
        let mut picture = Vec::new();
        for y in (w.y.max(0) as usize)..((w.y + w.height) as usize).min(shot.height) {
            let row: Vec<(usize, usize, [u8; 3])> = ((w.x.max(0) as usize + 480)..((w.x + w.width) as usize).min(shot.width))
                .map(|x| (x, y, shot.at(x, y)))
                .filter(|(_, _, [cr, cg, cb])| *cr.max(cg).max(cb) as i32 - *cr.min(cg).min(cb) as i32 > 100)
                .collect();
            if row.len() > 100 {
                l = l.min(row[0].0);
                r = r.max(row[row.len() - 1].0);
                (t, b) = (t.min(y), b.max(y));
                picture.extend(row);
            }
        }
        (l, r, t, b, picture)
    };
    let still = isle.keep_shot("files-preview-video-still").await;
    let (left, right, _, bottom, before) = saturated(&still);
    assert!(right > left + 200, "the video's still is drawn: {left}..{right}");

    // Play: the bright glyph at the leading end of the row under the still, which the
    // thumbnailer edges with a film strip wider than the bars.
    let glyph: Vec<(usize, usize)> = (bottom + 4..bottom + 140)
        .flat_map(|y| (left.saturating_sub(100)..left + 40).map(move |x| (x, y)))
        .filter(|&(x, y)| still.at(x, y).iter().all(|&c| c > 200))
        .collect();
    assert!(!glyph.is_empty(), "Play is under the still");
    let at = (
        glyph.iter().map(|p| p.0).sum::<usize>() as f64 / glyph.len() as f64,
        glyph.iter().map(|p| p.1).sum::<usize>() as f64 / glyph.len() as f64,
    );
    let test = isle.test().await;
    test.pointer_to(at.0, at.1).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    click(&isle, at, &[], 1).await;
    tokio::time::sleep(std::time::Duration::from_millis(2000)).await;
    let playing = isle.keep_shot("files-preview-video-playing").await;
    let (_, _, _, _, after) = saturated(&playing);
    let changed = before.iter().filter(|(x, y, c)| playing.at(*x, *y) != *c).count();
    assert!(changed > 500 && !after.is_empty(), "the frames move once played: {changed} pixels changed");

    reveal(&isle, &app, &tone).await;
    tokio::time::sleep(std::time::Duration::from_millis(800)).await;
    isle.keep_shot("files-preview-audio").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn hidden_files_shown_are_kept_across_launches() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-hidden").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    isle.chord(&[SUPER, SHIFT, KEY_DOT]).await;
    app.wait_for_part("id=\"toggle-hidden\"").await;
    let kept = isle.dir.join("files-state/isle/files.json");
    wait_until(|| async { std::fs::read_to_string(&kept).is_ok_and(|j| j.contains("\"hidden\": true")) }).await;
    std::process::Command::new("kill").arg(app.pid().to_string()).status().unwrap();
    wait_until(|| async { app.exited() }).await;

    // Started again, ⌘A takes .hidden with the rest.
    let (again, _) = start_files(&mut isle, &bin, &[]);
    isle.wait_for_window(APP).await;
    again.wait_for_part("serving FileManager1").await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    isle.chord(&[SUPER, KEY_A]).await;
    isle.chord(&[SUPER, KEY_C]).await;
    isle.chord(&[SUPER, SHIFT, KEY_O]).await;
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    isle.chord(&[SUPER, KEY_V]).await;
    wait_until(|| async { home.join("Documents/.hidden").exists() }).await;
}

const KEY_Q: u32 = 16;
const KEY_W: u32 = 17;

#[tokio::test(flavor = "multi_thread")]
async fn a_question_outlives_its_window_in_the_copy_window_and_quit_waits_for_it() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-copy-window").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;

    // A copy onto a taken name waits on its question, shown as an alert on the window.
    std::fs::write(home.join("Documents/notes.md"), "old\n").unwrap();
    reveal(&isle, &app, &home.join("notes.md")).await;
    isle.chord(&[SUPER, KEY_C]).await;
    isle.chord(&[SUPER, SHIFT, KEY_O]).await;
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    isle.chord(&[SUPER, KEY_V]).await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    isle.keep_shot("files-question-alert").await;

    // ⌘Q closes the window; with the question waiting, the Copy window asks it.
    isle.chord(&[SUPER, KEY_Q]).await;
    wait_until(|| async { isle.windows().await.into_iter().any(|w| w.app_id == APP && w.title == "Copy") }).await;
    assert_eq!(isle.windows().await.into_iter().filter(|w| w.app_id == APP).count(), 1, "only the Copy window");
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    isle.keep_shot("files-copy-window").await;
    assert!(!app.exited());

    // Return takes Keep Both; the job ends and Files with it.
    isle.chord(&[ENTER]).await;
    wait_until(|| async { home.join("Documents/notes 2.md").exists() }).await;
    wait_until(|| async { app.exited() }).await;
    assert!(!app.printed_part("panicked"));
}

#[tokio::test(flavor = "multi_thread")]
async fn markup_takes_the_keyboard_and_asks_before_closing_with_changes() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-markup-keys").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    let shot = home.join("Pictures/tall.png");
    let before = std::fs::read(&shot).unwrap();
    let uri = format!("file://{}", shot.display());
    let look = || async { isle.windows().await.into_iter().find(|w| w.title == "Quick Look") };
    let show = || async {
        isle.bus
            .call_method(
                Some(APP),
                "/io/github/alexparlett/Isle/QuickLook1",
                Some("io.github.alexparlett.Isle.QuickLook1"),
                "Show",
                &(vec![uri.as_str()], 0u32, "", (0i32, 0i32, 0i32, 0i32), "markup", ""),
            )
            .await
            .unwrap();
        wait_until(|| async { look().await.is_some() }).await;
        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
        look().await.unwrap()
    };
    let test = isle.test().await;

    // An arrow, then ⌘Z: nothing is left to save, so ⌘W closes at once.
    let w = show().await;
    let (cx, cy) = (w.x as f64 + w.width as f64 / 2., w.y as f64 + w.height as f64 / 2. + 40.);
    test.pointer_to(cx - 60., cy - 60.).await.unwrap();
    test.button(272, true).await.unwrap();
    for step in 1..=10 {
        test.pointer_to(cx - 60. + 10. * step as f64, cy - 60. + 10. * step as f64).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    test.button(272, false).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    isle.chord(&[SUPER, KEY_Z]).await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    isle.chord(&[SUPER, KEY_W]).await;
    wait_until(|| async { look().await.is_none() }).await;

    // Space leaves Markup open; the Text tool takes typing.
    let w = show().await;
    isle.chord(&[SPACE]).await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(look().await.is_some(), "Space does not close Quick Look while Markup is on");
    let text_tool = (w.x as f64 + 16. + 6. * 34. + 15., w.y as f64 + 52. + 20.);
    click(&isle, text_tool, &[], 1).await;
    click(&isle, (w.x as f64 + w.width as f64 / 2., w.y as f64 + w.height as f64 / 2.), &[], 1).await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    type_text(&isle, "hi").await;
    isle.chord(&[ENTER]).await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;

    // With the text unsaved ⌘W asks; Escape is Cancel, Return is Save.
    isle.chord(&[SUPER, KEY_W]).await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert!(look().await.is_some(), "closing asks first");
    isle.keep_shot("files-markup-ask").await;
    isle.chord(&[ESC]).await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(look().await.is_some(), "Cancel keeps Quick Look");
    isle.chord(&[SUPER, KEY_W]).await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    isle.chord(&[ENTER]).await;
    wait_until(|| async { look().await.is_none() }).await;
    assert_ne!(std::fs::read(&shot).unwrap(), before, "Save wrote the text");
    assert!(!app.printed_part("panicked"));
}

const KEY_M: u32 = 50;

#[tokio::test(flavor = "multi_thread")]
async fn a_shot_from_its_thumbnail_takes_the_keyboard_and_draws_only_with_a_tool() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-markup-shot").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    let shot = home.join("Pictures/tall.png");
    let before = std::fs::read(&shot).unwrap();
    let trashed = home.join(".local/share/Trash/files/tall.png");
    let uri = format!("file://{}", shot.display());
    let look = || async { isle.windows().await.into_iter().find(|w| w.title == "Quick Look") };
    let show = || async {
        isle.bus
            .call_method(
                Some(APP),
                "/io/github/alexparlett/Isle/QuickLook1",
                Some("io.github.alexparlett.Isle.QuickLook1"),
                "Show",
                &(vec![uri.as_str()], 0u32, "isle:capture-thumbnail", (0i32, 0i32, 0i32, 0i32), "shot", ""),
            )
            .await
            .unwrap();
        wait_until(|| async { look().await.is_some_and(|w| w.focused) }).await;
        tokio::time::sleep(std::time::Duration::from_millis(800)).await;
        look().await.unwrap()
    };
    let test = isle.test().await;
    let scribble = |w: isle_ipc::WindowInfo| {
        let test = test.clone();
        async move {
            let (cx, cy) = (w.x as f64 + w.width as f64 / 2., w.y as f64 + w.height as f64 / 2. + 40.);
            test.pointer_to(cx - 60., cy - 60.).await.unwrap();
            test.button(272, true).await.unwrap();
            for step in 1..=10 {
                test.pointer_to(cx - 60. + 10. * step as f64, cy - 60. + 10. * step as f64).await.unwrap();
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            test.button(272, false).await.unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(300)).await;
        }
    };

    // It takes the keyboard and cannot be minimised.
    let w = show().await;
    isle.chord(&[SUPER, KEY_M]).await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    assert!(!look().await.unwrap().minimised, "a float is not minimised");

    // No tool is chosen, so a drag draws nothing; ⌘C copies the picture and Escape is Done.
    scribble(w).await;
    isle.keep_shot("files-markup-shot").await;
    isle.chord(&[SUPER, KEY_C]).await;
    let index = isle.dir.join("state/isle/clipboard/index.json");
    wait_until(|| async { std::fs::read_to_string(&index).is_ok_and(|t| t.contains("image/png")) }).await;
    isle.chord(&[ESC]).await;
    wait_until(|| async { look().await.is_none() }).await;
    assert_eq!(std::fs::read(&shot).unwrap(), before, "nothing was drawn");
    assert!(!trashed.exists());

    // With the Pen chosen it draws, and ⌘W saves without asking.
    let w = show().await;
    click(&isle, (w.x as f64 + 16. + 15., w.y as f64 + 52. + 20.), &[], 1).await;
    scribble(w).await;
    isle.chord(&[SUPER, KEY_W]).await;
    wait_until(|| async { look().await.is_none() }).await;
    wait_until(|| async { trashed.exists() }).await;
    assert_eq!(std::fs::read(&trashed).unwrap(), before, "the original is in the Trash");
    assert_ne!(std::fs::read(&shot).unwrap(), before, "the marked-up shot took its place");
    assert!(!app.printed_part("panicked"));
}

/// Shows `path` in Quick Look as the capture thumbnail does.
async fn show_shot(isle: &Isle, path: &std::path::Path) {
    let uri = format!("file://{}", path.display());
    isle.bus
        .call_method(
            Some(APP),
            "/io/github/alexparlett/Isle/QuickLook1",
            Some("io.github.alexparlett.Isle.QuickLook1"),
            "Show",
            &(vec![uri.as_str()], 0u32, "isle:capture-thumbnail", (0i32, 0i32, 0i32, 0i32), "shot", ""),
        )
        .await
        .unwrap();
    wait_until(|| async { isle.windows().await.iter().any(|w| w.title == "Quick Look" && w.focused) }).await;
}

/// The size of each image in clipboard history, newest first.
fn copied_sizes(isle: &Isle) -> Vec<(u64, u64)> {
    let index = std::fs::read(isle.dir.join("state/isle/clipboard/index.json")).unwrap_or_default();
    let items: Vec<serde_json::Value> = serde_json::from_slice(&index).unwrap_or_default();
    items.iter().filter_map(|i| Some((i["size"][0].as_u64()?, i["size"][1].as_u64()?))).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_shot_takes_the_open_window_and_is_the_one_copied() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-shot-again").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    let (red, tall) = (home.join("Pictures/red.png"), home.join("Pictures/tall.png"));
    let before = [std::fs::read(&red).unwrap(), std::fs::read(&tall).unwrap()];
    show_shot(&isle, &red).await;
    tokio::time::sleep(std::time::Duration::from_millis(800)).await;
    let w = isle.windows().await.into_iter().find(|w| w.title == "Quick Look").unwrap();
    let test = isle.test().await;

    // A pen stroke on the first shot, unsaved when the second arrives.
    click(&isle, (w.x as f64 + 16. + 15., w.y as f64 + 52. + 20.), &[], 1).await;
    let (cx, cy) = (w.x as f64 + w.width as f64 / 2., w.y as f64 + w.height as f64 / 2. + 40.);
    test.pointer_to(cx - 60., cy).await.unwrap();
    test.button(272, true).await.unwrap();
    for step in 1..=10 {
        test.pointer_to(cx - 60. + 10. * step as f64, cy).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    test.button(272, false).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;

    show_shot(&isle, &tall).await;
    tokio::time::sleep(std::time::Duration::from_millis(800)).await;
    isle.keep_shot("files-shot-again").await;
    isle.chord(&[SUPER, KEY_C]).await;
    wait_until(|| async { copied_sizes(&isle).first() == Some(&(100, 300)) }).await;
    // Caps Lock types a capital, and ⌘C is still ⌘C.
    let copies = copied_sizes(&isle).len();
    isle.chord(&[CAPS_LOCK]).await;
    isle.chord(&[SUPER, KEY_C]).await;
    wait_until(|| async { copied_sizes(&isle).len() == copies + 1 }).await;
    isle.chord(&[CAPS_LOCK]).await;
    isle.chord(&[ESC]).await;
    wait_until(|| async { !isle.windows().await.iter().any(|w| w.title == "Quick Look") }).await;
    wait_until(|| async { std::fs::read(&red).unwrap() != before[0] }).await;
    assert_eq!(std::fs::read(&tall).unwrap(), before[1], "the stroke went on the shot it was drawn on");
    assert!(!app.printed_part("panicked"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_shot_copied_and_closed_at_once_is_on_the_clipboard_after_files_quits() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-shot-closed").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    let browser = isle.wait_for_window(APP).await.id;
    app.wait_for_part("serving FileManager1").await;
    let shot = home.join("Pictures/wide.png");
    write_png(&shot, 3840, 2160, [40, 60, 160]);
    show_shot(&isle, &shot).await;
    assert!(isle.windows_proxy().await.close(browser).await.unwrap());
    wait_until(|| async { isle.windows().await.iter().filter(|w| w.app_id == APP).count() == 1 }).await;
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;

    isle.chord(&[SUPER, KEY_C]).await;
    isle.chord(&[ESC]).await;
    wait_until(|| async { app.exited() }).await;
    wait_until(|| async { copied_sizes(&isle).first() == Some(&(3840, 2160)) }).await;
    // Pasted as text the shot is its path, which Isle now offers itself.
    let test = isle.test().await;
    wait_until(|| async { test.clipboard().await.unwrap() == shot.display().to_string() }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_shot_is_copied_as_its_window_opens_and_with_its_marks_as_it_closes() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-shot-early").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    let browser = isle.wait_for_window(APP).await.id;
    app.wait_for_part("serving FileManager1").await;
    let shot = home.join("Pictures/red.png");
    show_shot(&isle, &shot).await;
    isle.chord(&[SUPER, KEY_C]).await;
    wait_until(|| async { copied_sizes(&isle) == [(400, 300)] }).await;

    assert!(isle.windows_proxy().await.close(browser).await.unwrap());
    tokio::time::sleep(std::time::Duration::from_millis(800)).await;
    let w = isle.windows().await.into_iter().find(|w| w.title == "Quick Look").unwrap();
    let test = isle.test().await;
    click(&isle, (w.x as f64 + 16. + 15., w.y as f64 + 52. + 20.), &[], 1).await;
    let (cx, cy) = (w.x as f64 + w.width as f64 / 2., w.y as f64 + w.height as f64 / 2. + 40.);
    test.pointer_to(cx - 60., cy).await.unwrap();
    test.button(272, true).await.unwrap();
    for step in 1..=10 {
        test.pointer_to(cx - 60. + 10. * step as f64, cy).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    test.button(272, false).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    // The first Escape drops the pen, the second is Done.
    isle.chord(&[SUPER, KEY_C]).await;
    isle.chord(&[ESC]).await;
    isle.chord(&[ESC]).await;
    wait_until(|| async { app.exited() }).await;
    wait_until(|| async { copied_sizes(&isle) == [(400, 300), (400, 300)] }).await;
    let plain = |name: &str| {
        let file = std::fs::File::open(isle.dir.join("state/isle/clipboard").join(name)).unwrap();
        let mut reader = png::Decoder::new(std::io::BufReader::new(file)).read_info().unwrap();
        let mut buf = vec![0; reader.output_buffer_size()];
        let info = reader.next_frame(&mut buf).unwrap();
        let mut pixels = buf[..info.buffer_size()].chunks(info.color_type.samples());
        let first = pixels.next().unwrap();
        pixels.all(|p| p == first)
    };
    assert!(plain("1-1"), "the first copy is the picture as it was");
    assert!(!plain("2-0"), "the second copy has the stroke");
    assert!(!app.printed_part("panicked"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_band_selects_new_items_are_named_in_place_and_middle_and_option_clicks_open() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-band").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    let w = isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let test = isle.test().await;

    // A band from the empty space under the rows up to notes.md takes notes.md and todo.txt.
    let (from, to) = (list_row(&w, 8.), list_row(&w, 4.));
    test.pointer_to(from.0, from.1).await.unwrap();
    test.button(272, true).await.unwrap();
    for step in 1..=10 {
        let y = from.1 + (to.1 - from.1) * step as f64 / 10.;
        test.pointer_to(from.0 - 3. * step as f64, y).await.unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    isle.keep_shot("files-band").await;
    test.button(272, false).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    isle.chord(&[SUPER, KEY_C]).await;
    isle.chord(&[SUPER, SHIFT, KEY_O]).await;
    app.wait_for_part("id=\"go-documents\"").await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    isle.chord(&[SUPER, KEY_V]).await;
    wait_until(|| async { home.join("Documents/notes.md").exists() && home.join("Documents/todo.txt").exists() }).await;
    assert!(!home.join("Documents/Pictures").exists(), "the band stopped at notes.md");

    // Return on notes.md opens its name with the extension left out: typing keeps .md.
    reveal(&isle, &app, &home.join("Documents/notes.md")).await;
    isle.chord(&[ENTER]).await;
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    type_text(&isle, "plan").await;
    isle.chord(&[ENTER]).await;
    wait_until(|| async { home.join("Documents/plan.md").exists() }).await;

    // New Folder opens its name: typed and Return names it.
    isle.chord(&[SUPER, SHIFT, KEY_N]).await;
    wait_until(|| async { home.join("Documents/untitled folder").exists() }).await;
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    type_text(&isle, "made").await;
    isle.chord(&[ENTER]).await;
    wait_until(|| async { home.join("Documents/made").is_dir() }).await;

    // New file the same.
    isle.chord(&[SUPER, ALT, SHIFT, KEY_N]).await;
    wait_until(|| async { home.join("Documents/untitled").exists() }).await;
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    type_text(&isle, "fresh").await;
    isle.chord(&[ENTER]).await;
    wait_until(|| async { home.join("Documents/fresh").is_file() }).await;

    // Home again; a middle click on Development opens it in a tab, where New Folder makes its
    // folder.
    isle.chord(&[SUPER, SHIFT, KEY_H]).await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let dev = list_row(&w, 0.);
    test.pointer_to(dev.0, dev.1).await.unwrap();
    test.button(274, true).await.unwrap();
    test.button(274, false).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    isle.keep_shot("files-middle-click").await;
    isle.chord(&[SUPER, SHIFT, KEY_N]).await;
    wait_until(|| async { home.join("Development/untitled folder").exists() }).await;
    isle.chord(&[ESC]).await;

    // ⌥-double-click a folder: it opens in a window of its own and this one closes.
    isle.chord(&[SUPER, SHIFT, KEY_H]).await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let docs = (list_row(&w, 1.).0, list_row(&w, 1.).1 + 30.);
    click(&isle, docs, &[ALT], 2).await;
    tokio::time::sleep(std::time::Duration::from_millis(800)).await;
    let browsers = isle.windows().await.into_iter().filter(|x| x.app_id == APP).count();
    assert_eq!(browsers, 1, "the window closed as the folder opened");
    isle.chord(&[SUPER, SHIFT, KEY_N]).await;
    wait_until(|| async { home.join("Documents/untitled folder").exists() }).await;
    assert!(!app.printed_part("panicked"));
}

const KEY_T: u32 = 20;
const KEY_G: u32 = 34;
const TAB: u32 = 15;

#[tokio::test(flavor = "multi_thread")]
async fn tabs_go_to_folder_typing_and_redo_by_keys() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-keys").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let pause = |ms| tokio::time::sleep(std::time::Duration::from_millis(ms));

    // A second tab on Documents; ⌃Tab and ⌃⇧Tab move between them, New Folder in each.
    isle.chord(&[SUPER, KEY_T]).await;
    pause(400).await;
    isle.chord(&[SUPER, SHIFT, KEY_O]).await;
    pause(400).await;
    isle.chord(&[CTRL, TAB]).await;
    pause(300).await;
    isle.chord(&[SUPER, SHIFT, KEY_N]).await;
    wait_until(|| async { home.join("untitled folder").exists() }).await;
    isle.chord(&[ESC]).await;
    isle.chord(&[CTRL, SHIFT, TAB]).await;
    pause(300).await;
    isle.chord(&[SUPER, SHIFT, KEY_N]).await;
    wait_until(|| async { home.join("Documents/untitled folder").exists() }).await;
    isle.chord(&[ESC]).await;

    // ⌘W closes the Documents tab; Go to Folder completes "pic" with Tab and goes there.
    isle.chord(&[SUPER, KEY_W]).await;
    pause(400).await;
    assert_eq!(isle.windows().await.into_iter().filter(|w| w.app_id == APP).count(), 1);
    isle.chord(&[SUPER, SHIFT, KEY_G]).await;
    pause(400).await;
    type_text(&isle, "pic").await;
    pause(400).await;
    isle.chord(&[TAB]).await;
    pause(200).await;
    isle.keep_shot("files-go-to-folder").await;
    isle.chord(&[ENTER]).await;
    pause(400).await;
    isle.chord(&[SUPER, SHIFT, KEY_N]).await;
    wait_until(|| async { home.join("Pictures/untitled folder").exists() }).await;
    isle.chord(&[ESC]).await;

    // Home: typing "to" selects todo.txt, ⌥↑ the first item; ⌘⌫, ⌘Z and ⇧⌘Z trash it again.
    isle.chord(&[SUPER, SHIFT, KEY_H]).await;
    pause(500).await;
    type_text(&isle, "to").await;
    pause(200).await;
    isle.chord(&[SUPER, BACKSPACE]).await;
    wait_until(|| async { !home.join("todo.txt").exists() }).await;
    pause(300).await;
    isle.chord(&[SUPER, KEY_Z]).await;
    wait_until(|| async { home.join("todo.txt").exists() }).await;
    pause(300).await;
    isle.chord(&[SUPER, SHIFT, KEY_Z]).await;
    wait_until(|| async { !home.join("todo.txt").exists() }).await;
    pause(300).await;
    isle.chord(&[ALT, UP]).await;
    pause(200).await;
    isle.chord(&[SUPER, KEY_C]).await;
    isle.chord(&[SUPER, SHIFT, KEY_O]).await;
    pause(400).await;
    isle.chord(&[SUPER, KEY_V]).await;
    wait_until(|| async { home.join("Documents/Development").is_dir() }).await;

    // ⌘W with one tab closes the window.
    isle.chord(&[SUPER, KEY_W]).await;
    wait_until(|| async { !isle.windows().await.into_iter().any(|w| w.app_id == APP) }).await;
    assert!(!app.printed_part("panicked"));
}

const MENU_KEY: u32 = 127;

/// A secondary click at `at`.
async fn secondary(isle: &Isle, at: (f64, f64)) {
    let test = isle.test().await;
    test.pointer_to(at.0, at.1).await.unwrap();
    test.button(273, true).await.unwrap();
    test.button(273, false).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
}

/// Whether the shell's menu by a window is open.
async fn window_menu_open(isle: &Isle) -> bool {
    let shell = isle_ipc::shell::ShellProxy::new(&isle.bus).await.unwrap();
    shell.list().await.unwrap().into_iter().any(|s| s.name == "window-menu" && s.open)
}

/// Waits for Files to finish listing a folder after the `before` listings it had logged.
async fn listed_after(app: &Client, before: usize) {
    wait_until(|| async { app.lines_with("listed").len() > before }).await;
}

/// A secondary click whose menu the compositor draws outside the window.
async fn context_menu(isle: &Isle, at: (f64, f64)) {
    secondary(isle, at).await;
    wait_until(|| async { window_menu_open(isle).await }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn context_menus_act_on_what_was_clicked() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-context").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    let w = isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    app.wait_for_part("listed").await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let pause = |ms| tokio::time::sleep(std::time::Duration::from_millis(ms));
    let files = || async { isle.windows().await.into_iter().filter(|x| x.app_id == APP).count() };

    // An item's menu: typing a row's name selects it, Return chooses. Get Info opens its window.
    context_menu(&isle, list_row(&w, 4.)).await;
    isle.keep_shot("files-context-item").await;
    type_text(&isle, "get").await;
    isle.chord(&[ENTER]).await;
    wait_until(|| async { files().await == 2 }).await;
    pause(400).await;
    isle.chord(&[SUPER, KEY_W]).await;
    wait_until(|| async { files().await == 1 }).await;
    pause(300).await;

    // With notes.md selected, todo.txt's menu acts on todo.txt alone, and the selection stays.
    click(&isle, list_row(&w, 4.), &[], 1).await;
    context_menu(&isle, list_row(&w, 5.)).await;
    isle.keep_shot("files-context-ring").await;
    type_text(&isle, "copy").await;
    isle.chord(&[ENTER]).await;
    wait_until(|| async { !window_menu_open(&isle).await }).await;
    pause(300).await;
    let before = app.lines_with("listed").len();
    isle.chord(&[SUPER, SHIFT, KEY_O]).await;
    listed_after(&app, before).await;
    isle.chord(&[SUPER, KEY_V]).await;
    wait_until(|| async { home.join("Documents/todo.txt").exists() }).await;
    assert!(!home.join("Documents/notes.md").exists(), "only the item clicked was copied");

    // The background's menu: New Folder.
    context_menu(&isle, (w.x as f64 + 500., w.y as f64 + 500.)).await;
    isle.keep_shot("files-context-background").await;
    type_text(&isle, "new").await;
    isle.chord(&[ENTER]).await;
    wait_until(|| async { home.join("Documents/untitled folder").exists() }).await;
    isle.chord(&[ESC]).await;

    // A sidebar row's menu: Open in New Tab on Pictures, where New Folder then lands.
    let pictures = (w.x as f64 + 60., w.y as f64 + 52. + 8. + 28. + 12. + 24. + 28. * 3. + 14.);
    context_menu(&isle, pictures).await;
    let before = app.lines_with("listed").len();
    type_text(&isle, "open").await;
    isle.chord(&[ENTER]).await;
    listed_after(&app, before).await;
    isle.chord(&[SUPER, SHIFT, KEY_N]).await;
    wait_until(|| async { home.join("Pictures/untitled folder").exists() }).await;
    isle.chord(&[ESC]).await;

    // Escape closes a menu without choosing.
    context_menu(&isle, (w.x as f64 + 500., w.y as f64 + 500.)).await;
    isle.chord(&[ESC]).await;
    pause(200).await;

    // A tab's menu: Close Other Tabs leaves one, which ⌘W then closes with the window.
    context_menu(&isle, (w.x as f64 + 300., w.y as f64 + 52. + 15.)).await;
    isle.keep_shot("files-context-tab").await;
    for _ in 0..3 {
        isle.chord(&[DOWN]).await;
    }
    isle.chord(&[ENTER]).await;
    wait_until(|| async { kept_tabs(&isle).matches("Folder").count() == 1 }).await;

    // The Menu key opens the selection's menu from the keyboard: Duplicate.
    let before = app.lines_with("listed").len();
    isle.chord(&[SUPER, SHIFT, KEY_H]).await;
    listed_after(&app, before).await;
    click(&isle, list_row(&w, 4.), &[], 1).await;
    isle.chord(&[MENU_KEY]).await;
    wait_until(|| async { window_menu_open(&isle).await }).await;
    isle.keep_shot("files-context-key").await;
    type_text(&isle, "dup").await;
    isle.chord(&[ENTER]).await;
    wait_until(|| async {
        std::fs::read_dir(&home).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("notes")).count() == 2
    })
    .await;

    isle.chord(&[SUPER, KEY_W]).await;
    wait_until(|| async { files().await == 0 }).await;
    assert!(!app.printed_part("panicked"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pull_down_opens_under_its_button_drawn_by_the_shell() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-pull-down").await;
    let (app, _home) = start_files(&mut isle, &bin, &[]);
    let w = isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let kept = isle.dir.join("files-state/isle/files.json");
    let flat = || std::fs::read_to_string(&kept).unwrap_or_default().split_whitespace().collect::<String>();
    let menu = || async {
        let shell = isle_ipc::shell::ShellProxy::new(&isle.bus).await.unwrap();
        shell.list().await.unwrap().into_iter().find(|s| s.name == "window-menu" && s.open)
    };

    // Group and Sort, in the toolbar's centre.
    let button = (w.x as f64 + 776., w.y as f64 + 26.);
    click(&isle, button, &[], 1).await;
    wait_until(|| async { menu().await.is_some() }).await;
    isle.keep_shot("files-pull-down").await;
    let surface = menu().await.unwrap();
    // The surface reaches past the menu by the shadow's room.
    assert!((w.y + 40 - 64..w.y + 40 + 16).contains(&surface.y), "under the button: {surface:?} {w:?}");
    assert!((w.x + 760 - 64..w.x + 776).contains(&surface.x), "by its leading edge: {surface:?} {w:?}");

    // Escape closes it, and the button opens it again once Files has heard.
    isle.chord(&[ESC]).await;
    wait_until(|| async { menu().await.is_none() }).await;
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    click(&isle, button, &[], 1).await;
    wait_until(|| async { menu().await.is_some() }).await;

    // Use Groups, its first row, reaches Files.
    isle.chord(&[DOWN]).await;
    isle.chord(&[ENTER]).await;
    wait_until(|| async { menu().await.is_none() }).await;
    wait_until(|| async { flat().contains("\"group\":\"Kind\"") }).await;
    assert!(!app.printed_part("panicked"));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_toolbar_more_path_menu_sidebar_toggle_and_fold() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-toolbar").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    let w = isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    app.wait_for_part("listed").await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let pause = |ms| tokio::time::sleep(std::time::Duration::from_millis(ms));
    let test = isle.test().await;

    // More (…), left of the preview toggle and the search field: the selection's menu.
    click(&isle, list_row(&w, 4.), &[], 1).await;
    let right = w.x as f64 + w.width as f64 - 16.;
    let more = (right - 180. - 4. - 30. - 4. - 15., w.y as f64 + 26.);
    click(&isle, more, &[], 1).await;
    wait_until(|| async { window_menu_open(&isle).await }).await;
    isle.keep_shot("files-toolbar-more").await;
    type_text(&isle, "dup").await;
    isle.chord(&[ENTER]).await;
    wait_until(|| async {
        std::fs::read_dir(&home).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("notes")).count() == 2
    })
    .await;

    // A secondary click on the title: the path menu, not the window's.
    secondary(&isle, (w.x as f64 + 220. + 16. + 64. + 8. + 30., w.y as f64 + 20.)).await;
    isle.keep_shot("files-toolbar-path-secondary").await;
    isle.chord(&[ESC]).await;
    pause(300).await;
    // ⌘-click on the title: the path menu; its second row is the folder above.
    let title = (w.x as f64 + 220. + 16. + 64. + 8. + 30., w.y as f64 + 20.);
    click(&isle, title, &[SUPER], 1).await;
    pause(300).await;
    isle.keep_shot("files-toolbar-path").await;
    isle.chord(&[DOWN]).await;
    isle.chord(&[DOWN]).await;
    isle.chord(&[ENTER]).await;
    pause(400).await;
    isle.chord(&[SUPER, SHIFT, KEY_N]).await;
    let above = home.parent().unwrap().join("untitled folder");
    wait_until(|| async { above.exists() }).await;
    isle.chord(&[ESC]).await;

    // Hide Sidebar at the sidebar's top trailing corner, then Show Sidebar in the toolbar.
    let hide = (w.x as f64 + 220. - 8. - 15., w.y as f64 + 26.);
    test.pointer_to(hide.0, hide.1).await.unwrap();
    pause(200).await;
    click(&isle, hide, &[], 1).await;
    pause(300).await;
    isle.keep_shot("files-toolbar-no-sidebar").await;
    let show = (w.x as f64 + 16. + 52. + 15., w.y as f64 + 26.);
    test.pointer_to(show.0, show.1).await.unwrap();
    pause(200).await;
    click(&isle, show, &[], 1).await;
    pause(300).await;
    isle.keep_shot("files-toolbar-sidebar-back").await;

    // The title's icon dragged onto Documents in the sidebar carries the folder shown there.
    reveal(&isle, &app, &home.join("Development/isle")).await;
    pause(300).await;
    let icon = (w.x as f64 + 220. + 16. + 64. + 8. + 4. + 8., w.y as f64 + 18.);
    let documents = (w.x as f64 + 80., w.y as f64 + 52. + 8. + 28. + 12. + 24. + 28. + 14.);
    test.pointer_to(icon.0, icon.1).await.unwrap();
    pause(200).await;
    test.button(272, true).await.unwrap();
    pause(150).await;
    for step in 1..=8 {
        let f = step as f64 / 8.;
        test.pointer_to(icon.0 + (documents.0 - icon.0) * f, icon.1 + (documents.1 - icon.1) * f).await.unwrap();
        pause(40).await;
    }
    pause(300).await;
    isle.keep_shot("files-toolbar-proxy-drag").await;
    test.button(272, false).await.unwrap();
    wait_until(|| async { home.join("Documents/Development/isle").is_dir() }).await;

    // Narrowed by its trailing edge, the toolbar folds.
    let edge = (w.x as f64 + w.width as f64 - 2., w.y as f64 + w.height as f64 / 2.);
    test.pointer_to(edge.0, edge.1).await.unwrap();
    test.button(272, true).await.unwrap();
    for step in 1..=8 {
        test.pointer_to(edge.0 - 100. * step as f64, edge.1).await.unwrap();
        pause(30).await;
    }
    test.button(272, false).await.unwrap();
    pause(500).await;
    isle.keep_shot("files-toolbar-narrow").await;
    assert!(!app.printed_part("panicked"));
}

/// A drag held at `from`, through `via` (resting there `rest` ms), to `to`, with `mods` held.
async fn drag_via(isle: &Isle, from: (f64, f64), via: &[((f64, f64), u64)], to: (f64, f64), mods: &[u32]) {
    let test = isle.test().await;
    let pause = |ms| tokio::time::sleep(std::time::Duration::from_millis(ms));
    test.pointer_to(from.0, from.1).await.unwrap();
    pause(150).await;
    test.button(272, true).await.unwrap();
    pause(150).await;
    for m in mods {
        test.key(*m, true).await.unwrap();
    }
    let mut at = from;
    for &(point, rest) in via.iter().chain(std::iter::once(&(to, 300))) {
        for step in 1..=6 {
            let f = step as f64 / 6.;
            test.pointer_to(at.0 + (point.0 - at.0) * f, at.1 + (point.1 - at.1) * f).await.unwrap();
            pause(30).await;
        }
        at = point;
        pause(rest).await;
    }
    test.button(272, false).await.unwrap();
    for m in mods.iter().rev() {
        test.key(*m, false).await.unwrap();
    }
    pause(400).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn drags_spring_folders_open_take_modifiers_tabs_and_new_favourites() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-drops").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    let w = isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let side = |i: f64| (w.x as f64 + 80., w.y as f64 + 52. + 8. + 28. + 12. + 24. + 28. * i + 14.);

    // ⌥ held onto Downloads copies todo.txt, leaving it at home.
    drag_via(&isle, list_row(&w, 5.), &[], list_row(&w, 2.), &[ALT]).await;
    wait_until(|| async { home.join("Downloads/todo.txt").exists() }).await;
    assert!(home.join("todo.txt").exists(), "⌥ copies");

    // A folder under the drag for a moment opens; dropped in its space, notes.md moves in.
    drag_via(&isle, list_row(&w, 4.), &[(list_row(&w, 1.), 1200)], (w.x as f64 + 600., w.y as f64 + 600.), &[]).await;
    wait_until(|| async { home.join("Documents/notes.md").exists() }).await;
    assert!(!home.join("notes.md").exists(), "within a volume it moves");
    isle.keep_shot("files-drop-spring").await;

    // A second tab on Pictures; back in the first, todo.txt dropped on that tab goes there.
    isle.chord(&[SUPER, KEY_T]).await;
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    click(&isle, side(3.), &[], 1).await;
    isle.chord(&[CTRL, SHIFT, TAB]).await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    isle.chord(&[SUPER, SHIFT, KEY_H]).await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let tabs = |i: f64| (w.x as f64 + 220. + (w.width as f64 - 220. - 30.) * (i + 0.5) / 2., w.y as f64 + 52. + 15.);
    isle.keep_shot("files-drop-tabs").await;
    let rows_with_tabs = |i: f64| (list_row(&w, i).0, list_row(&w, i).1 + 30.);
    drag_via(&isle, rows_with_tabs(4.), &[], tabs(1.), &[]).await;
    wait_until(|| async { home.join("Pictures/todo.txt").exists() }).await;

    // Development dropped at the top edge of Downloads in the sidebar becomes a Favourite there.
    drag_via(&isle, rows_with_tabs(0.), &[], (side(2.).0, side(2.).1 - 12.), &[]).await;
    let marks = home.join(".config/gtk-3.0/bookmarks");
    wait_until(|| async { std::fs::read_to_string(&marks).is_ok_and(|t| t.contains("Development")) }).await;
    assert!(home.join("Development").is_dir(), "a new Favourite moves nothing");
    isle.keep_shot("files-drop-favourite").await;
    assert!(!app.printed_part("panicked"));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_sidebar_collapses_its_groups_reorders_favourites_and_shows_the_trash_full() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-sidebar").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    let w = isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let pause = |ms| tokio::time::sleep(std::time::Duration::from_millis(ms));
    let test = isle.test().await;
    let kept = isle.dir.join("files-state/isle/files.json");
    let side = |i: f64| (w.x as f64 + 80., w.y as f64 + 52. + 8. + 28. + 12. + 24. + 28. * i + 14.);

    // Pictures dragged to the top half of Documents goes before it, kept in Files' state.
    test.pointer_to(side(3.).0, side(3.).1).await.unwrap();
    pause(150).await;
    test.button(272, true).await.unwrap();
    for step in 1..=6 {
        let y = side(3.).1 + (side(1.).1 - 6. - side(3.).1) * step as f64 / 6.;
        test.pointer_to(side(3.).0, y).await.unwrap();
        pause(40).await;
    }
    pause(200).await;
    isle.keep_shot("files-sidebar-reorder").await;
    test.button(272, false).await.unwrap();
    wait_until(|| async {
        std::fs::read_to_string(&kept).is_ok_and(|t| {
            let (p, d) = (t.find("Pictures\""), t.find("Documents\""));
            p.is_some() && d.is_some() && p < d
        })
    })
    .await;

    // Favourites' heading collapses its rows and the state is kept.
    let heading = (w.x as f64 + 60., w.y as f64 + 52. + 8. + 28. + 12. + 12.);
    test.pointer_to(heading.0, heading.1).await.unwrap();
    pause(200).await;
    click(&isle, heading, &[], 1).await;
    wait_until(|| async { std::fs::read_to_string(&kept).is_ok_and(|t| t.split_whitespace().collect::<String>().contains("\"collapsed\":[\"Favourites\"]")) }).await;
    isle.keep_shot("files-sidebar-collapsed").await;
    click(&isle, heading, &[], 1).await;
    wait_until(|| async { std::fs::read_to_string(&kept).is_ok_and(|t| t.split_whitespace().collect::<String>().contains("\"collapsed\":[]")) }).await;

    // Moving todo.txt to the Trash fills the Trash's symbol.
    reveal(&isle, &app, &home.join("todo.txt")).await;
    isle.chord(&[SUPER, BACKSPACE]).await;
    wait_until(|| async { !home.join("todo.txt").exists() }).await;
    pause(600).await;
    isle.keep_shot("files-sidebar-trash-full").await;
    assert!(!app.printed_part("panicked"));
}

#[tokio::test(flavor = "multi_thread")]
async fn list_columns_sort_resize_are_kept_and_the_trash_has_its_own() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-columns-list").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    let w = isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let pause = |ms| tokio::time::sleep(std::time::Duration::from_millis(ms));
    let test = isle.test().await;
    let kept = isle.dir.join("files-state/isle/files.json");
    let flat = || std::fs::read_to_string(&kept).unwrap_or_default().split_whitespace().collect::<String>();
    isle.keep_shot("files-list-columns").await;

    // Size's heading sorts by size, kept for the folder.
    let right = w.x as f64 + w.width as f64 - 16.;
    let header_y = w.y as f64 + 52. + 12.;
    let kind_left = right - 140.;
    let size_mid = kind_left - 16. - 40.;
    click(&isle, (size_mid, header_y), &[], 1).await;
    wait_until(|| async { flat().contains("\"sort\":\"Size\"") }).await;

    // Kind's leading divider dragged left widens it, kept too.
    let divider = (kind_left - 8., header_y);
    test.pointer_to(divider.0, divider.1).await.unwrap();
    pause(150).await;
    test.button(272, true).await.unwrap();
    for step in 1..=5 {
        test.pointer_to(divider.0 - 12. * step as f64, divider.1).await.unwrap();
        pause(40).await;
    }
    test.button(272, false).await.unwrap();
    wait_until(|| async { flat().contains("\"widths\":[0,0,0,0,200") }).await;

    // The Trash shows Original Location and Date Deleted.
    reveal(&isle, &app, &home.join("todo.txt")).await;
    isle.chord(&[SUPER, BACKSPACE]).await;
    wait_until(|| async { !home.join("todo.txt").exists() }).await;
    let trash = (w.x as f64 + 60., w.y as f64 + 52. + 8. + 28. + 12. + 24. + 28. * 4. + 12. + 24. + 28. + 14.);
    pause(600).await;
    test.pointer_to(trash.0, trash.1).await.unwrap();
    pause(200).await;
    click(&isle, trash, &[], 1).await;
    pause(800).await;
    isle.keep_shot("files-list-trash").await;
    assert!(!app.printed_part("panicked"));
}

#[tokio::test(flavor = "multi_thread")]
async fn list_opens_folders_in_place_by_disclosure_and_keys() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-disclosure").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    let w = isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let pause = |ms| tokio::time::sleep(std::time::Duration::from_millis(ms));

    // Pictures' triangle opens it in place.
    let triangle = (w.x as f64 + 220. + 16. + 8. + 2., list_row(&w, 3.).1);
    let test = isle.test().await;
    test.pointer_to(triangle.0, triangle.1).await.unwrap();
    pause(150).await;
    click(&isle, triangle, &[], 1).await;
    pause(500).await;
    isle.keep_shot("files-disclosure-click").await;

    // Development selected, → opens it, ↓ reaches isle inside it, which ⌘C copies.
    click(&isle, list_row(&w, 0.), &[], 1).await;
    isle.chord(&[RIGHT]).await;
    pause(500).await;
    isle.chord(&[DOWN]).await;
    pause(200).await;
    isle.keep_shot("files-disclosure-keys").await;
    isle.chord(&[SUPER, KEY_C]).await;
    isle.chord(&[SUPER, SHIFT, KEY_O]).await;
    pause(400).await;
    isle.chord(&[SUPER, KEY_V]).await;
    wait_until(|| async { home.join("Documents/isle/Cargo.toml").exists() }).await;
    assert!(!app.printed_part("panicked"));
}

#[tokio::test(flavor = "multi_thread")]
async fn columns_resize_fit_and_show_the_preview_only_while_it_is_on() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-columns-resize").await;
    let (app, _home) = start_files(&mut isle, &bin, &[]);
    let w = isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    isle.chord(&[SUPER, KEY_3]).await;
    app.wait_for_part("id=\"as-columns\"").await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let pause = |ms| tokio::time::sleep(std::time::Duration::from_millis(ms));
    let test = isle.test().await;
    let column_row = |i: f64| (w.x as f64 + 220. + 120., w.y as f64 + 52. + 4. + 28. * i + 14.);

    // Pictures chosen, then red.png in its column: the preview column shows while Show
    // Preview is on (⇧⌘P), not after.
    click(&isle, column_row(3.), &[], 1).await;
    click(&isle, (column_row(0.).0 + 240., column_row(0.).1), &[], 1).await;
    pause(400).await;
    isle.keep_shot("files-columns-preview-on").await;
    isle.chord(&[SUPER, SHIFT, KEY_P]).await;
    pause(400).await;
    isle.keep_shot("files-columns-preview-off").await;

    // The first column's divider dragged right widens it; a double-click fits it.
    let edge = (w.x as f64 + 220. + 240., w.y as f64 + 300.);
    test.pointer_to(edge.0, edge.1).await.unwrap();
    pause(150).await;
    test.button(272, true).await.unwrap();
    for step in 1..=5 {
        test.pointer_to(edge.0 + 20. * step as f64, edge.1).await.unwrap();
        pause(40).await;
    }
    test.button(272, false).await.unwrap();
    pause(300).await;
    isle.keep_shot("files-columns-wider").await;
    let wider = (edge.0 + 100., edge.1);
    test.pointer_to(wider.0, wider.1).await.unwrap();
    pause(150).await;
    click(&isle, wider, &[], 2).await;
    pause(300).await;
    isle.keep_shot("files-columns-fitted").await;
    assert!(!app.printed_part("panicked"));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_preview_widens_shows_more_and_aliases_carry_a_badge() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-preview").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    std::os::unix::fs::symlink(home.join("notes.md"), home.join("notes alias")).unwrap();
    let w = isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let pause = |ms| tokio::time::sleep(std::time::Duration::from_millis(ms));
    let test = isle.test().await;
    let kept = isle.dir.join("files-state/isle/files.json");

    reveal(&isle, &app, &home.join("Pictures/red.png")).await;
    isle.chord(&[SUPER, SHIFT, KEY_P]).await;
    pause(800).await;
    isle.keep_shot("files-preview-facts").await;

    // The pane's leading edge dragged left widens it, kept.
    let edge = (w.x as f64 + w.width as f64 - 260., w.y as f64 + 400.);
    test.pointer_to(edge.0, edge.1).await.unwrap();
    pause(150).await;
    test.button(272, true).await.unwrap();
    for step in 1..=5 {
        test.pointer_to(edge.0 - 16. * step as f64, edge.1).await.unwrap();
        pause(40).await;
    }
    test.button(272, false).await.unwrap();
    wait_until(|| async { std::fs::read_to_string(&kept).is_ok_and(|t| t.contains("\"preview_width\": 340")) }).await;

    isle.chord(&[SUPER, SHIFT, KEY_H]).await;
    pause(600).await;
    isle.keep_shot("files-preview-alias").await;

    // Narrowed, the window folds its preview before its sidebar; shown again by hand, it stays.
    let boxes = isle.windows_proxy().await;
    boxes.set_box(w.id, w.x, w.y, 900, 700).await.unwrap();
    pause(800).await;
    isle.keep_shot("files-preview-folded").await;
    isle.chord(&[SUPER, SHIFT, KEY_P]).await;
    pause(300).await;
    isle.chord(&[SUPER, SHIFT, KEY_P]).await;
    pause(600).await;
    isle.keep_shot("files-preview-kept").await;
    assert!(!app.printed_part("panicked"));
}

const KEY_DOT_: u32 = 52;

#[tokio::test(flavor = "multi_thread")]
async fn an_open_panel_takes_files_keys_go_to_folder_quick_look_and_hidden_files() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-panel-keys").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    let frontend = zbus::connection::Builder::address(isle.bus_address().as_str()).unwrap().build().await.unwrap();
    frontend.request_name("org.freedesktop.portal.Desktop").await.unwrap();
    let pause = |ms| tokio::time::sleep(std::time::Duration::from_millis(ms));
    let looks = || async { isle.windows().await.iter().filter(|w| w.app_id == APP && w.title == "Quick Look").count() };

    let mut options = std::collections::HashMap::new();
    options.insert("current_folder".to_owned(), owned(bytes_of(&home)));
    let asked = tokio::spawn(file_chooser(frontend.clone(), "OpenFile", "/org/freedesktop/portal/desktop/request/1_1/k", options));
    app.wait_for_part("choose").await;
    pause(800).await;

    // ⇧⌘. shows .hidden; typing "." selects it.
    isle.chord(&[SUPER, SHIFT, KEY_DOT_]).await;
    pause(400).await;
    isle.keep_shot("files-panel-hidden").await;

    // ⇧⌘G, "pic", Tab, Return: Pictures; typing "red" selects red.png; Space shows it in
    // Quick Look and again hides it.
    isle.chord(&[SUPER, SHIFT, KEY_G]).await;
    pause(400).await;
    type_text(&isle, "pic").await;
    pause(400).await;
    isle.chord(&[TAB]).await;
    isle.chord(&[ENTER]).await;
    pause(600).await;
    type_text(&isle, "red").await;
    // A Space within a second of typing joins the name typed.
    pause(1200).await;
    isle.chord(&[SPACE]).await;
    wait_until(|| async { looks().await == 1 }).await;
    isle.keep_shot("files-panel-quick-look").await;
    isle.chord(&[SPACE]).await;
    wait_until(|| async { looks().await == 0 }).await;
    pause(300).await;

    // ⌘F, "tall", Return: a search under Pictures finds tall.png; Escape leaves it.
    isle.chord(&[SUPER, KEY_F]).await;
    pause(300).await;
    type_text(&isle, "tall").await;
    isle.chord(&[ENTER]).await;
    pause(800).await;
    isle.keep_shot("files-panel-search").await;
    isle.chord(&[ESC]).await;
    pause(500).await;
    assert_eq!(asked.is_finished(), false, "Escape in search keeps the panel");

    // notes.md dragged from the Files window onto the panel: its folder shown, it chosen;
    // Return opens it.
    let all = isle.windows().await;
    let files = all.iter().find(|x| x.app_id == APP && x.title != "Open").unwrap().clone();
    let panel = all.iter().find(|x| x.app_id == APP && x.title == "Open").unwrap().clone();
    let boxes = isle.windows_proxy().await;
    boxes.set_box(files.id, 0, 100, 900, 700).await.unwrap();
    boxes.set_box(panel.id, 960, 100, 900, 600).await.unwrap();
    pause(600).await;
    let from = (260., 100. + 52. + 24. + 28. * 4. + 14.);
    drag_via(&isle, from, &[], (1400., 400.), &[]).await;
    pause(600).await;
    isle.keep_shot("files-panel-dropped").await;
    let panel_at = (1400., 650.);
    test_click_panel(&isle, panel_at).await;
    isle.chord(&[ENTER]).await;
    let (response, results) = tokio::time::timeout(std::time::Duration::from_secs(10), asked).await.expect("the panel answers").unwrap();
    assert_eq!(response, 0);
    let uris: Vec<String> = results["uris"].try_clone().unwrap().try_into().unwrap();
    assert!(uris[0].ends_with("/notes.md"), "{uris:?}");

    // ⌘. cancels a panel, as Escape does.
    let mut options = std::collections::HashMap::new();
    options.insert("current_folder".to_owned(), owned(bytes_of(&home)));
    let again = tokio::spawn(file_chooser(frontend.clone(), "OpenFile", "/org/freedesktop/portal/desktop/request/1_1/k2", options));
    wait_until(|| async { isle.windows().await.iter().any(|x| x.app_id == APP && x.title == "Open") }).await;
    pause(800).await;
    isle.chord(&[SUPER, KEY_DOT_]).await;
    let (response, _) = tokio::time::timeout(std::time::Duration::from_secs(10), again).await.expect("the panel answers").unwrap();
    assert_eq!(response, 1);
    assert!(!app.printed_part("panicked"));
}

/// A click on the panel's empty foot, bringing it to the front without choosing anything.
async fn test_click_panel(isle: &Isle, at: (f64, f64)) {
    let test = isle.test().await;
    test.pointer_to(at.0, at.1).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    click(isle, at, &[], 1).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_copy_offers_try_again() {
    use std::os::unix::fs::PermissionsExt;
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-try-again").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    let w = isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let pause = |ms| tokio::time::sleep(std::time::Duration::from_millis(ms));
    let locked = home.join("Documents");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o555)).unwrap();

    reveal(&isle, &app, &home.join("notes.md")).await;
    isle.chord(&[SUPER, KEY_C]).await;
    isle.chord(&[SUPER, SHIFT, KEY_O]).await;
    pause(500).await;
    isle.chord(&[SUPER, KEY_V]).await;
    pause(1200).await;
    isle.keep_shot("files-try-again").await;

    // The folder writable again, Try Again (the leading button) copies.
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
    let try_again = (w.x as f64 + w.width as f64 / 2. - 62., w.y as f64 + 52. + TRY_AGAIN_Y);
    let test = isle.test().await;
    test.pointer_to(try_again.0, try_again.1).await.unwrap();
    pause(200).await;
    click(&isle, try_again, &[], 1).await;
    wait_until(|| async { locked.join("notes.md").exists() }).await;
    assert!(!app.printed_part("panicked"));
}

/// Try Again's height under the toolbar in a one-failure alert.
const TRY_AGAIN_Y: f64 = 150.;

#[tokio::test(flavor = "multi_thread")]
async fn quick_look_rotates_a_picture_left() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-rotate").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    let pause = |ms| tokio::time::sleep(std::time::Duration::from_millis(ms));
    reveal(&isle, &app, &home.join("Pictures/red.png")).await;
    isle.chord(&[SPACE]).await;
    let look = loop {
        if let Some(w) = isle.windows().await.into_iter().find(|w| w.title == "Quick Look") {
            break w;
        }
        pause(50).await;
    };
    pause(1200).await;
    isle.keep_shot("files-rotate-toolbar").await;
    let rotate = (look.x as f64 + look.width as f64 - ROTATE_FROM_RIGHT, look.y as f64 + 26.);
    let test = isle.test().await;
    test.pointer_to(rotate.0, rotate.1).await.unwrap();
    pause(200).await;
    click(&isle, rotate, &[], 1).await;
    // red.png was 400 by 300.
    // A PNG's width and height are the IHDR's first eight bytes.
    let size = |p: &std::path::Path| {
        let b = std::fs::read(p).unwrap_or_default();
        (b.len() > 24).then(|| (u32::from_be_bytes(b[16..20].try_into().unwrap()), u32::from_be_bytes(b[20..24].try_into().unwrap())))
    };
    let red = home.join("Pictures/red.png");
    wait_until(|| async { size(&red) == Some((300, 400)) }).await;
    assert!(home.join(".local/share/Trash/files/red.png").exists(), "the original is in the Trash");
    assert!(!app.printed_part("panicked"));
}

/// Rotate Left's distance from Quick Look's trailing edge.
const ROTATE_FROM_RIGHT: f64 = 240.;

const F2: u32 = 60;
const DELETE: u32 = 111;

#[tokio::test(flavor = "multi_thread")]
async fn v1s_keys_right_size_the_sidebar_edge_and_archives_expanding() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-v1-keys").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    let w = isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    let pause = |ms| tokio::time::sleep(std::time::Duration::from_millis(ms));
    let test = isle.test().await;
    let kept = isle.dir.join("files-state/isle/files.json");
    let flat = || std::fs::read_to_string(&kept).unwrap_or_default().split_whitespace().collect::<String>();

    // Kind's divider's menu fits the column, and Return goes to the menu.
    let right = w.x as f64 + w.width as f64 - 16.;
    let header_y = w.y as f64 + 52. + 12.;
    let divider = (right - 140. - 8., header_y);
    secondary(&isle, divider).await;
    isle.keep_shot("files-divider-menu").await;
    isle.chord(&[DOWN]).await;
    isle.chord(&[ENTER]).await;
    wait_until(|| async {
        let f = flat();
        f.find("\"widths\":[0,0,0,0,").is_some_and(|at| !f[at + 19..].starts_with('0'))
    })
    .await;
    assert!(home.join("todo.txt").exists() && home.join("notes.md").exists(), "Return went to the menu, not a rename");

    // The sidebar's trailing edge dragged right widens it, kept.
    let edge = (w.x as f64 + 220., w.y as f64 + 400.);
    test.pointer_to(edge.0, edge.1).await.unwrap();
    pause(150).await;
    test.button(272, true).await.unwrap();
    for step in 1..=5 {
        test.pointer_to(edge.0 + 12. * step as f64, edge.1).await.unwrap();
        pause(40).await;
    }
    test.button(272, false).await.unwrap();
    wait_until(|| async { flat().contains("\"sidebar_width\":280") }).await;
    isle.keep_shot("files-sidebar-wider").await;

    // F2 renames; Delete moves to the Trash.
    reveal(&isle, &app, &home.join("todo.txt")).await;
    isle.chord(&[F2]).await;
    pause(300).await;
    type_text(&isle, "done").await;
    isle.chord(&[ENTER]).await;
    wait_until(|| async { home.join("done.txt").exists() }).await;
    pause(300).await;
    isle.chord(&[DELETE]).await;
    wait_until(|| async { !home.join("done.txt").exists() }).await;

    // Backspace goes to the enclosing folder with the one left chosen; Ctrl+H shows hidden files.
    reveal(&isle, &app, &home.join("Pictures/red.png")).await;
    pause(300).await;
    isle.chord(&[BACKSPACE]).await;
    pause(600).await;
    isle.chord(&[DELETE]).await;
    wait_until(|| async { !home.join("Pictures").exists() }).await;
    isle.chord(&[CTRL, KEY_H]).await;
    wait_until(|| async { flat().contains("\"hidden\":true") }).await;

    // An archive with no default app expands beside itself when opened.
    let packing = isle.dir.join("packing");
    std::fs::create_dir_all(&packing).unwrap();
    std::fs::write(packing.join("inside.txt"), "packed\n").unwrap();
    let made = std::process::Command::new("bsdtar")
        .arg("-a")
        .arg("-cf")
        .arg(home.join("bundle.zip"))
        .arg("-C")
        .arg(&packing)
        .arg("inside.txt")
        .status();
    if made.is_ok_and(|s| s.success()) {
        reveal(&isle, &app, &home.join("bundle.zip")).await;
        pause(300).await;
        isle.chord(&[SUPER, DOWN]).await;
        wait_until(|| async { home.join("bundle/inside.txt").exists() }).await;
    }
    assert!(!app.printed_part("panicked"));
}

/// The folders Files keeps as its windows' tabs, from its state.
fn kept_tabs(isle: &Isle) -> String {
    std::fs::read_to_string(isle.dir.join("files-state/isle/files.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .map(|v| v["data"]["windows"].to_string())
        .unwrap_or_default()
}

/// Waits for a Files window to hold the keyboard: Files prints "listed" before its window is mapped.
async fn files_focused(isle: &Isle) {
    wait_until(|| async { isle.windows().await.iter().any(|w| w.app_id == APP && w.focused) }).await;
}

async fn quit_files(isle: &Isle, app: &Client) {
    isle.chord(&[SUPER, KEY_Q]).await;
    wait_until(|| async { app.exited() }).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn close_windows_when_quitting_opens_fresh_unless_restored() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-close-windows").await;
    let home = isle.dir.join("files-home");
    std::fs::create_dir_all(home.join("Documents")).unwrap();
    let (app, _) = start_files(&mut isle, &bin, &[]);
    app.wait_for_part("listed").await;
    files_focused(&isle).await;
    // Go › Documents: a window's tabs are kept as they change.
    isle.chord(&[SHIFT, SUPER, KEY_O]).await;
    wait_until(|| async { kept_tabs(&isle).contains("Documents") }).await;
    quit_files(&isle, &app).await;

    std::fs::create_dir_all(home.join(".config/isle")).unwrap();
    std::fs::write(
        home.join(".config/isle/settings.kdl"),
        "windows {\n    close-windows-when-quitting #true\n}\n",
    )
    .unwrap();
    // Session restore's launch reopens it whatever the switch says.
    let (app, _) = start_files(&mut isle, "env", &["ISLE_RESTORED=1", &bin]);
    app.wait_for_part("listed").await;
    files_focused(&isle).await;
    quit_files(&isle, &app).await;
    assert!(kept_tabs(&isle).contains("Documents"), "{}", kept_tabs(&isle));

    let (app, _) = start_files(&mut isle, &bin, &[]);
    app.wait_for_part("listed").await;
    files_focused(&isle).await;
    quit_files(&isle, &app).await;
    assert!(!kept_tabs(&isle).contains("Documents"), "{}", kept_tabs(&isle));
}

const KEY_2: u32 = 3;

/// The panel moved to a known box, in List, with Development opened in place under its row.
async fn panel_with_development_open(isle: &Isle, files: u64) -> isle_ipc::WindowInfo {
    let panel = loop {
        let found = isle.windows().await.into_iter().find(|w| w.app_id == APP && w.id != files);
        if let Some(found) = found {
            break found;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    };
    isle.windows_proxy().await.set_box(panel.id, 400, 100, 1000, 640).await.unwrap();
    wait_until(|| async { isle.window(panel.id).await.width == 1000 }).await;
    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    isle.chord(&[SUPER, KEY_2]).await;
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    click(isle, PANEL_TRIANGLE, &[], 1).await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    isle.window(panel.id).await
}

const PANEL_TRIANGLE: (f64, f64) = (583., 178.);
const PANEL_NESTED: (f64, f64) = (760., 206.);
const PANEL_CHOOSE: (f64, f64) = (1348., 716.);

#[tokio::test(flavor = "multi_thread")]
async fn a_panel_chooses_and_opens_a_folder_inside_an_open_folder() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-panel-tree").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    let files = isle.wait_for_window(APP).await.id;
    app.wait_for_part("serving FileManager1").await;
    let frontend = zbus::connection::Builder::address(isle.bus_address().as_str()).unwrap().build().await.unwrap();
    frontend.request_name("org.freedesktop.portal.Desktop").await.unwrap();

    // A folder request: isle, inside Development opened in place, selected and Choose clicked.
    let mut options = std::collections::HashMap::new();
    options.insert("directory".to_owned(), owned(true));
    options.insert("current_folder".to_owned(), owned(bytes_of(&home)));
    let asked = tokio::spawn(file_chooser(frontend.clone(), "OpenFile", "/org/freedesktop/portal/desktop/request/1_1/n", options));
    app.wait_for_part("choose").await;
    panel_with_development_open(&isle, files).await;
    isle.keep_shot("files-panel-tree-open").await;
    click(&isle, PANEL_NESTED, &[], 1).await;
    isle.keep_shot("files-panel-tree-chosen").await;
    test_click_panel(&isle, PANEL_CHOOSE).await;
    let (response, results) = tokio::time::timeout(std::time::Duration::from_secs(10), asked).await.expect("the panel answers").unwrap();
    assert_eq!(response, 0);
    let uris: Vec<String> = results["uris"].try_clone().unwrap().try_into().unwrap();
    assert!(uris[0].ends_with("/Development/isle"), "{uris:?}");
    wait_until(|| async { isle.windows().await.iter().filter(|w| w.app_id == APP).count() == 1 }).await;

    // A file request: a double-click goes into isle, where Cargo.toml is opened.
    let mut options = std::collections::HashMap::new();
    options.insert("current_folder".to_owned(), owned(bytes_of(&home)));
    let asked = tokio::spawn(file_chooser(frontend.clone(), "OpenFile", "/org/freedesktop/portal/desktop/request/1_1/o", options));
    wait_until(|| async { isle.windows().await.iter().filter(|w| w.app_id == APP).count() == 2 }).await;
    panel_with_development_open(&isle, files).await;
    click(&isle, PANEL_NESTED, &[], 2).await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    isle.keep_shot("files-panel-tree-into").await;
    type_text(&isle, "car").await;
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    isle.chord(&[ENTER]).await;
    let (response, results) = tokio::time::timeout(std::time::Duration::from_secs(10), asked).await.expect("the panel answers").unwrap();
    assert_eq!(response, 0);
    let uris: Vec<String> = results["uris"].try_clone().unwrap().try_into().unwrap();
    assert!(uris[0].ends_with("/Development/isle/Cargo.toml"), "{uris:?}");
    assert!(!app.printed_part("panicked"));
}

const KEY_Y: u32 = 21;

#[tokio::test(flavor = "multi_thread")]
async fn option_cmd_y_takes_quick_look_full_screen_over_its_caller_and_back() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-look-full").await;
    let (app, home) = start_files(&mut isle, &bin, &[]);
    let files = isle.wait_for_window(APP).await.id;
    app.wait_for_part("serving FileManager1").await;
    reveal(&isle, &app, &home.join("Pictures/red.png")).await;
    isle.chord(&[SPACE]).await;
    let look = loop {
        if let Some(w) = isle.windows().await.into_iter().find(|w| w.title == "Quick Look") {
            break w;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    };
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let before = isle.window(look.id).await;

    isle.chord(&[ALT, SUPER, KEY_Y]).await;
    wait_until(|| async {
        let w = isle.window(look.id).await;
        (w.x, w.y, w.width, w.height, w.mode.as_str()) == (0, 0, 1920, 1080, "fullscreen")
    })
    .await;
    let w = isle.window(look.id).await;
    assert_eq!(w.desktop, isle.window(files).await.desktop, "no Space of its own");
    assert_eq!(isle.windows().await[0].id, look.id, "over its caller");

    isle.chord(&[ALT, SUPER, KEY_Y]).await;
    wait_until(|| async {
        let w = isle.window(look.id).await;
        w.mode != "fullscreen" && (w.width, w.height) == (before.width, before.height)
    })
    .await;
    assert_eq!(isle.windows().await[0].id, look.id);

    // Closed, ⌥⌘Y opens it straight into full screen.
    isle.chord(&[SPACE]).await;
    wait_until(|| async { !isle.windows().await.iter().any(|w| w.title == "Quick Look") }).await;
    isle.chord(&[ALT, SUPER, KEY_Y]).await;
    wait_until(|| async {
        isle.windows().await.iter().any(|w| w.title == "Quick Look" && w.mode == "fullscreen" && w.width == 1920)
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_panel_wider_than_its_parent_is_centred_on_it_and_kept_on_its_screen() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-panel-narrow").await;
    let (app, _home) = start_files(&mut isle, &bin, &[]);
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    let asking = isle.client("isle.test.Red", "ff0000");
    asking.wait_for("keyboard-enter").await;
    asking.send("export");
    let handle = loop {
        let line = asking.lines.lock().unwrap().iter().find_map(|l| l.strip_prefix("exported ").map(str::to_owned));
        if let Some(handle) = line {
            break handle;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    };
    let parent = isle.wait_for_window("isle.test.Red").await.id;
    isle.windows_proxy().await.set_box(parent, 1500, 300, 300, 200).await.unwrap();
    wait_until(|| async { isle.window(parent).await.width == 300 }).await;
    let frontend = zbus::connection::Builder::address(isle.bus_address().as_str()).unwrap().build().await.unwrap();
    frontend.request_name("org.freedesktop.portal.Desktop").await.unwrap();
    let parent_handle: &'static str = Box::leak(format!("wayland:{handle}").into_boxed_str());
    let _asked = tokio::spawn(async move {
        frontend
            .call_method(
                Some("org.freedesktop.impl.portal.desktop.isle"),
                "/org/freedesktop/portal/desktop",
                Some("org.freedesktop.impl.portal.FileChooser"),
                "OpenFile",
                &(
                    zbus::zvariant::ObjectPath::try_from("/org/freedesktop/portal/desktop/request/1_1/n").unwrap(),
                    "isle.test.Red",
                    parent_handle,
                    "Open",
                    std::collections::HashMap::<String, zbus::zvariant::OwnedValue>::new(),
                ),
            )
            .await
    });
    let panel = loop {
        if let Some(found) = isle.windows().await.into_iter().find(|w| w.app_id == APP && w.parent == parent) {
            break found;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    };
    tokio::time::sleep(std::time::Duration::from_millis(600)).await;
    let panel = isle.window(panel.id).await;
    let host = isle.window(parent).await;
    eprintln!("PANEL {panel:?}\nHOST {host:?}");
    assert!(panel.x >= 0 && panel.x + panel.width <= 1920, "whole on its screen: {panel:?}");
    assert!(panel.y >= 48 && panel.y + panel.height <= 1080, "under the strip: {panel:?}");
    let centre = panel.x + panel.width / 2;
    let host_centre = host.x + host.width / 2;
    assert!(panel.x + panel.width == 1920 || (centre - host_centre).abs() <= 1, "centred on its parent: {panel:?} {host:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_panel_for_a_full_screen_x11_window_floats_over_it() {
    let Some(bin) = files_bin() else {
        eprintln!("skipped: build isle-files first");
        return;
    };
    let mut isle = Isle::start("files-panel-x11").await;
    let (app, _home) = start_files(&mut isle, &bin, &[]);
    isle.wait_for_window(APP).await;
    app.wait_for_part("serving FileManager1").await;
    let game = isle.x11_client(&["--class", "isle.test.X11Game", "--colour", "00ff00"]).await;
    game.wait_for_part("xid ").await;
    let xid = game.lines_with("xid ")[0].trim_start_matches("xid ").to_owned();
    let parent = isle.wait_for_window("isle.test.X11Game").await.id;
    game.send("fullscreen");
    wait_until(|| async { isle.window(parent).await.mode == "fullscreen" }).await;

    let frontend = zbus::connection::Builder::address(isle.bus_address().as_str()).unwrap().build().await.unwrap();
    frontend.request_name("org.freedesktop.portal.Desktop").await.unwrap();
    let handle: &'static str = Box::leak(format!("x11:{xid}").into_boxed_str());
    let _asked = tokio::spawn(async move {
        frontend
            .call_method(
                Some("org.freedesktop.impl.portal.desktop.isle"),
                "/org/freedesktop/portal/desktop",
                Some("org.freedesktop.impl.portal.FileChooser"),
                "OpenFile",
                &(
                    zbus::zvariant::ObjectPath::try_from("/org/freedesktop/portal/desktop/request/1_1/x").unwrap(),
                    "isle.test.X11Game",
                    handle,
                    "Open",
                    std::collections::HashMap::<String, zbus::zvariant::OwnedValue>::new(),
                ),
            )
            .await
    });
    let panel = loop {
        if let Some(found) = isle.windows().await.into_iter().find(|w| w.app_id == APP && w.title == "Open") {
            break found;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    };
    assert_eq!(panel.parent, parent, "{panel:?}");
    let host = isle.window(parent).await;
    assert_eq!(panel.desktop, host.desktop, "on the game's Space");
    wait_until(|| async { isle.windows().await[0].id == panel.id && isle.window(panel.id).await.focused }).await;
    // The panel is listed as soon as it maps, before it is placed over the game.
    let centred = |w: &isle_ipc::WindowInfo| (w.x + w.width / 2 - 960).abs() <= 1;
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    let panel = loop {
        let now = isle.window(panel.id).await;
        if centred(&now) || std::time::Instant::now() > deadline {
            break now;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    };
    assert!(centred(&panel), "centred over it: {panel:?}");
}

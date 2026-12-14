//! Updates: the check by source, a run through a fake paru with its progress, its
//! notes and Stop, and a restart owed in the island, the system menu and the note.
#![cfg(feature = "test-hooks")]

mod common;

use std::path::Path;

use common::{Isle, wait_until};
use isle_ipc::{menus::MenusProxy, notifications::NotificationsProxy, updates::UpdatesProxy};
use serde_json::Value;

const CTRL: u32 = 29;
const F2: u32 = 60;

/// pacman and paru for a run, doing what `mode` in their folder says; they say which ran.
const PARU: &str = r#"#!/bin/sh
here=$(dirname "$0")
[ "$1" = "-Qua" ] && { echo "xremap-hypr-bin 0.15.9-1 -> 0.15.15-1"; exit 0; }
echo "$(basename "$0") $*" >> "$here/ran"
mode=$(cat "$here/mode" 2>/dev/null)
echo ':: Synchronizing package databases...'
case "$mode" in
  refuse) echo 'Error executing command as another user: Request dismissed'; exit 1;;
  lock) echo 'error: failed to synchronize all databases (unable to lock database)'; exit 1;;
esac
echo 'Packages (2) alpha-1.0-1  beta-2.0-1'
echo ':: Processing package changes...'
[ "$mode" = slow ] && sleep 30
sleep 1
echo 'upgrading alpha...'
sleep 1
echo 'upgrading beta...'
echo ':: Running post-transaction hooks...'
exit 0
"#;

const CHECKUPDATES: &str =
    "#!/bin/sh\necho 'glibc 2.44-1 -> 2.44-2'\necho 'mesa 1:26.2.2-2 -> 1:26.2.6-1'\nexit 0\n";

fn script(path: &Path, text: &str) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// Isle's source as a git repository a commit ahead of the installed package.
fn isle_source(dir: &Path) {
    let src = dir.join("isle-src");
    std::fs::create_dir_all(&src).unwrap();
    let git = |args: &[&str]| {
        let ok = std::process::Command::new("git")
            .args(args)
            .current_dir(&src)
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@t")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@t")
            .status()
            .unwrap()
            .success();
        assert!(ok);
    };
    git(&["init", "-q", "-b", "main"]);
    std::fs::write(src.join("f"), "1").unwrap();
    git(&["add", "f"]);
    git(&["commit", "-qm", "one"]);
    std::fs::create_dir_all(dir.join("root/var/lib/pacman/local/isle-git-r1.g000000000000-1")).unwrap();
}

async fn start(name: &str, owed: bool) -> Isle {
    Isle::start_env(
        name,
        "wallpaper {\n    source \"#1c1c1f\"\n}\n",
        |dir| {
            std::fs::create_dir_all(dir.join("bin")).unwrap();
            script(&dir.join("bin/paru"), PARU);
            script(&dir.join("bin/pacman"), PARU);
            script(&dir.join("bin/checkupdates"), CHECKUPDATES);
            isle_source(dir);
            if owed {
                // The running kernel's modules are gone: the kernel was updated.
                std::fs::create_dir_all(dir.join("root/usr/lib/modules/0.0.0-new")).unwrap();
            }
        },
        move |dir| {
            let cli = Path::new(env!("CARGO_BIN_EXE_isle-compositor")).with_file_name("isle");
            let mut env = vec![
                (
                    "ISLE_PARU".into(),
                    dir.join("bin/paru").display().to_string(),
                ),
                (
                    "ISLE_PACMAN".into(),
                    dir.join("bin/pacman").display().to_string(),
                ),
                (
                    "ISLE_CHECKUPDATES".into(),
                    dir.join("bin/checkupdates").display().to_string(),
                ),
                ("ISLE_CLI".into(), cli.display().to_string()),
                ("ISLE_AUR_CHECKOUTS".into(), dir.join("aur").display().to_string()),
                ("ISLE_UPDATE_DIRECT".into(), "1".into()),
                (
                    "ISLE_UPDATES_ROOT".into(),
                    dir.join("root").display().to_string(),
                ),
                (
                    "ISLE_UPDATES_SOURCE".into(),
                    format!("file://{}#branch=main", dir.join("isle-src").display()),
                ),
            ];
            env.push(("PATH".into(), std::env::var("PATH").unwrap_or_default()));
            env
        },
    )
    .await
}

async fn status(isle: &Isle) -> Value {
    let text = UpdatesProxy::new(&isle.bus)
        .await
        .unwrap()
        .status()
        .await
        .unwrap();
    serde_json::from_str(&text).unwrap()
}

async fn notes(isle: &Isle) -> Vec<Value> {
    let text = NotificationsProxy::new(&isle.bus)
        .await
        .unwrap()
        .list()
        .await
        .unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    v["entries"].as_array().cloned().unwrap_or_default()
}

async fn note(isle: &Isle, summary: &str) -> Option<Value> {
    notes(isle)
        .await
        .into_iter()
        .find(|e| e["summary"] == summary)
}

async fn system_menu(isle: &Isle) -> Value {
    if bar(isle).await["open"] != 0 {
        isle.chord(&[CTRL, F2]).await;
        wait_until(|| async { bar(isle).await["open"] == 0 }).await;
    }
    bar(isle).await["titles"][0].clone()
}

async fn bar(isle: &Isle) -> Value {
    let text = MenusProxy::new(&isle.bus)
        .await
        .unwrap()
        .bar()
        .await
        .unwrap();
    serde_json::from_str(&text).unwrap()
}

fn item<'a>(menu: &'a Value, label: &str) -> Option<&'a Value> {
    menu["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["label"] == label)
}

async fn install(isle: &Isle, mode: &str) -> String {
    std::fs::write(isle.dir.join("bin/mode"), mode).unwrap();
    UpdatesProxy::new(&isle.bus)
        .await
        .unwrap()
        .install("")
        .await
        .unwrap()
}

async fn state(isle: &Isle) -> String {
    status(isle).await["progress"]["state"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_check_lists_each_source_and_the_menu_counts_them() {
    let isle = start("updates-check", false).await;
    UpdatesProxy::new(&isle.bus)
        .await
        .unwrap()
        .check()
        .await
        .unwrap();
    let s = status(&isle).await;
    let sources: Vec<&str> = s["pending"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["source"].as_str().unwrap())
        .collect();
    assert_eq!(
        sources,
        ["Repositories", "Repositories", "Isle", "Aur"],
        "{s}"
    );
    let isle_update = &s["pending"][2];
    assert_eq!(isle_update["name"], "isle-git");
    assert_eq!(isle_update["to"].as_str().unwrap().len(), 12);

    // Settings counts Isle's build; Store counts the system's row and the AUR's package.
    let system = system_menu(&isle).await;
    let update = item(&system, "System Settings…").unwrap();
    assert_eq!(
        (update["enabled"].clone(), update["badge"].clone()),
        (Value::Bool(true), Value::from("1"))
    );
    assert_eq!(item(&system, "Store…").unwrap()["badge"], "2");
    assert!(item(&system, "Restart to finish updating…").is_none());

    // Updates waiting show in the island, and the module opens where they are, with no page.
    assert!(isle.glyphs().await.contains(&"updates".to_owned()));
    isle.open_panel(None).await;
    wait_until(|| async { isle.module("updates").await["state"] == "4 updates" }).await;
    assert!(isle.module("updates").await["page"].is_null());

    // Isle waiting: paru runs the upgrade in repository and PKGBUILD mode, never the AUR.
    assert_eq!(install(&isle, "ok").await, "");
    wait_until(|| async { state(&isle).await == "Done" }).await;
    let ran = std::fs::read_to_string(isle.dir.join("bin/ran")).unwrap();
    assert_eq!(
        ran.trim(),
        "paru -Syu --mode=rp --noconfirm --skipreview --noprogressbar --sudo pkexec isle-git"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn isle_s_branch_gone_says_so_and_the_rest_is_still_checked() {
    let isle = start("updates-branch-gone", false).await;
    let renamed = std::process::Command::new("git")
        .args(["branch", "-m", "main", "elsewhere"])
        .current_dir(isle.dir.join("isle-src"))
        .status()
        .unwrap();
    assert!(renamed.success());
    UpdatesProxy::new(&isle.bus)
        .await
        .unwrap()
        .check()
        .await
        .unwrap();
    let s = status(&isle).await;
    let sources: Vec<&str> = s["pending"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["source"].as_str().unwrap())
        .collect();
    assert_eq!(sources, ["Repositories", "Repositories", "Aur"], "{s}");
    assert!(s["check_error"].is_null(), "{s}");
    assert!(
        s["isle_unchecked"]
            .as_str()
            .is_some_and(|w| w.starts_with("Isle's branch, main, is no longer on")),
        "{s}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn with_isle_up_to_date_the_run_is_pacman_alone() {
    let isle = start("updates-pacman", false).await;
    assert_eq!(install(&isle, "ok").await, "");
    wait_until(|| async { state(&isle).await == "Done" }).await;
    let ran = std::fs::read_to_string(isle.dir.join("bin/ran")).unwrap();
    assert_eq!(ran.trim(), "pacman -Syu --noconfirm --noprogressbar");
}

#[tokio::test(flavor = "multi_thread")]
async fn the_aur_builds_only_the_checkouts_store_reviewed() {
    let isle = start("updates-aur", false).await;
    let updates = UpdatesProxy::new(&isle.bus).await.unwrap();
    // Nothing waits in the repositories, so the AUR may build.
    script(&isle.dir.join("bin/checkupdates"), "#!/bin/sh\nexit 2\n");
    std::fs::write(isle.dir.join("bin/mode"), "ok").unwrap();
    updates.check().await.unwrap();
    assert_eq!(
        updates.install("aur:xremap-hypr-bin").await.unwrap(),
        "Review it in Store first: packages from the AUR are built only as reviewed there."
    );

    let checkout = isle.dir.join("aur/xremap-hypr-bin");
    std::fs::create_dir_all(&checkout).unwrap();
    let git = |args: &[&str]| {
        let out = std::process::Command::new("git")
            .args(args)
            .current_dir(&checkout)
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@t")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@t")
            .output()
            .unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    git(&["init", "-q"]);
    std::fs::write(checkout.join("PKGBUILD"), "pkgname=xremap-hypr-bin\n").unwrap();
    std::fs::write(checkout.join(".SRCINFO"), "pkgbase = xremap-hypr-bin\n\npkgname = xremap-hypr-bin\n").unwrap();
    git(&["add", "."]);
    git(&["commit", "-qm", "one"]);
    let commit = git(&["rev-parse", "HEAD"]);

    let part = format!("aur:xremap-hypr-bin;xremap-hypr-bin={commit}");
    assert_eq!(updates.install(&part).await.unwrap(), "");
    wait_until(|| async { state(&isle).await == "Done" }).await;
    let ran = std::fs::read_to_string(isle.dir.join("bin/ran")).unwrap();
    assert_eq!(
        ran.trim(),
        "paru -S --mode=pkgbuilds --noconfirm --skipreview --noprogressbar --sudo pkexec \
         --aururl http://127.0.0.1:1 --aurrpcurl http://127.0.0.1:1/rpc isle-reviewed/xremap-hypr-bin"
    );
    // paru builds from copies of the reviewed checkouts, named in its config.
    let build = isle.dir.join("aur-build");
    assert!(build.join("repo/xremap-hypr-bin/PKGBUILD").is_file());
    assert!(std::fs::read_to_string(build.join("paru.conf")).unwrap().starts_with("[isle-reviewed]"));
    wait_until(|| async { note(&isle, "xremap-hypr-bin was updated").await.is_some() }).await;

    // A commit the checkout doesn't have is never built.
    std::fs::remove_file(isle.dir.join("bin/ran")).unwrap();
    let part = format!("aur:xremap-hypr-bin;xremap-hypr-bin={}", "0".repeat(40));
    assert_eq!(updates.install(&part).await.unwrap(), "");
    wait_until(|| async { state(&isle).await == "Failed" }).await;
    assert_eq!(
        status(&isle).await["progress"]["reason"],
        "xremap-hypr-bin wasn't reviewed in Store at this version."
    );
    assert!(!isle.dir.join("bin/ran").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_run_counts_its_packages_shows_its_glyph_and_says_when_it_is_done() {
    let isle = start("updates-run", false).await;
    assert_eq!(install(&isle, "ok").await, "");
    wait_until(|| async {
        let s = status(&isle).await;
        s["progress"]["state"] == "Running"
            && s["progress"]["done"] == 1
            && s["progress"]["total"] == 2
    })
    .await;
    assert!(
        isle.glyphs().await.contains(&"updates".to_owned()),
        "{:?}",
        isle.glyphs().await
    );
    assert_eq!(install(&isle, "ok").await, "An update is already running.");
    wait_until(|| async { state(&isle).await == "Done" }).await;
    wait_until(|| async { note(&isle, "The system was updated").await.is_some() }).await;
    let n = note(&isle, "The system was updated").await.unwrap();
    assert_eq!(n["body"], "2 packages were updated.");
    // The run's glyph gives way to the waiting one: the fake check still finds updates.
    isle.open_panel(None).await;
    wait_until(|| async {
        let state = isle.module("updates").await["state"].clone();
        state.as_str().is_some_and(|s| s.ends_with("updates") || s == "Up to date")
    })
    .await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_run_says_why_and_a_refused_one_says_permission() {
    let isle = start("updates-fail", false).await;
    assert_eq!(install(&isle, "lock").await, "");
    wait_until(|| async { state(&isle).await == "Failed" }).await;
    wait_until(|| async { note(&isle, "Couldn't update the system").await.is_some() }).await;
    let n = note(&isle, "Couldn't update the system").await.unwrap();
    assert_eq!(
        n["body"],
        "Another program is installing packages. Try again when it has finished."
    );

    assert_eq!(install(&isle, "refuse").await, "");
    wait_until(|| async { state(&isle).await == "Refused" }).await;
    assert_eq!(
        status(&isle).await["progress"]["reason"],
        "Permission was not given."
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_ends_a_run_before_pacman_and_nothing_is_posted() {
    let isle = start("updates-stop", false).await;
    assert_eq!(install(&isle, "slow").await, "");
    wait_until(|| async { status(&isle).await["progress"]["total"] == 2 }).await;
    // The test's root has no pacman lock, whatever the host's has.
    assert_eq!(status(&isle).await["can_stop"], true);
    let why = UpdatesProxy::new(&isle.bus)
        .await
        .unwrap()
        .stop()
        .await
        .unwrap();
    assert_eq!(why, "");
    wait_until(|| async { state(&isle).await == "Stopped" }).await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert!(note(&isle, "Couldn't update the system").await.is_none());
    assert!(note(&isle, "The system was updated").await.is_none());
    let why = UpdatesProxy::new(&isle.bus)
        .await
        .unwrap()
        .stop()
        .await
        .unwrap();
    assert_eq!(why, "No update is running.");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_restart_owed_shows_in_the_island_the_menu_and_the_note() {
    let isle = start("updates-restart", true).await;
    wait_until(|| async {
        status(&isle).await["restart"] == serde_json::json!(["The kernel was updated"])
    })
    .await;
    wait_until(|| async { isle.glyphs().await.contains(&"updates".to_owned()) }).await;
    let system = system_menu(&isle).await;
    assert_eq!(
        item(&system, "Restart to finish updating…").unwrap()["enabled"],
        true
    );

    assert_eq!(install(&isle, "ok").await, "");
    wait_until(|| async { note(&isle, "The system was updated").await.is_some() }).await;
    let n = note(&isle, "The system was updated").await.unwrap();
    assert_eq!(n["body"], "Restart to finish updating.");
    assert!(
        n["actions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a[0] == "restart"),
        "{n}"
    );

    isle.open_panel(None).await;
    let module = isle.module("updates").await;
    assert_eq!(module["state"], "Restart to finish updating", "{module}");
}

#[tokio::test(flavor = "multi_thread")]
async fn get_installs_with_the_waiting_updates_and_the_aur_waits_for_them() {
    let isle = start("updates-get", false).await;
    std::fs::write(isle.dir.join("bin/mode"), "ok").unwrap();
    let updates = UpdatesProxy::new(&isle.bus).await.unwrap();
    updates.check().await.unwrap();
    assert_eq!(
        updates.install("install:aur:obs-vkcapture").await.unwrap(),
        "Update the system first."
    );
    assert_eq!(updates.install("install:cachyos:krita").await.unwrap(), "");
    wait_until(|| async { state(&isle).await == "Done" }).await;
    assert_eq!(
        status(&isle).await["progress"]["part"],
        "install:cachyos+updates:krita"
    );
    let ran = std::fs::read_to_string(isle.dir.join("bin/ran")).unwrap();
    assert_eq!(
        ran.trim(),
        "pacman -Syu --needed --noconfirm --noprogressbar krita"
    );
}

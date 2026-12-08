//! The supervisor restarts a compositor that died while a process it started still holds its
//! output open, as a frozen app does.

use std::{
    process::Command,
    time::{Duration, Instant},
};

#[test]
fn a_compositor_is_restarted_while_its_child_holds_its_output() {
    let dir = std::env::temp_dir().join(format!("isle-session-restart-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let runs = dir.join("runs");
    // The first start leaves a child holding stdout and stderr, then dies; the second ends
    // the session cleanly.
    let compositor = dir.join("compositor.sh");
    std::fs::write(
        &compositor,
        format!(
            "#!/bin/sh\necho start >> {runs}\nif [ $(wc -l < {runs}) -eq 1 ]; then\n  sleep 60 &\n  echo $! > {dir}/held\n  exit 1\nfi\nexit 0\n",
            runs = runs.display(),
            dir = dir.display(),
        ),
    )
    .unwrap();
    std::fs::set_permissions(
        &compositor,
        std::os::unix::fs::PermissionsExt::from_mode(0o755),
    )
    .unwrap();

    let started = Instant::now();
    let mut session = Command::new(env!("CARGO_BIN_EXE_isle-session"))
        .env("ISLE_COMPOSITOR", &compositor)
        .env("ISLE_SESSION_EXPORT", "0")
        .env("HOME", &dir)
        .env("XDG_STATE_HOME", dir.join("state"))
        .env("XDG_CONFIG_HOME", dir.join("config"))
        .env("XDG_RUNTIME_DIR", &dir)
        .spawn()
        .unwrap();
    let status = loop {
        if let Some(status) = session.try_wait().unwrap() {
            break Some(status);
        }
        if started.elapsed() > Duration::from_secs(15) {
            let _ = session.kill();
            break None;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    if let Ok(pid) = std::fs::read_to_string(dir.join("held")) {
        let _ = Command::new("kill").arg(pid.trim()).status();
    }
    let starts = std::fs::read_to_string(&runs)
        .unwrap_or_default()
        .lines()
        .count();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(starts, 2, "the compositor was started {starts} times");
    assert!(
        status.is_some_and(|s| s.success()),
        "the session did not end: {status:?}"
    );
}

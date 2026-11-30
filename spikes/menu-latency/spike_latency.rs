//! Spike probe for P20a 20a.1: presses, commits, renders and vblanks on CLOCK_MONOTONIC,
//! appended to `$XDG_RUNTIME_DIR/isle-spike-latency.log` while `isle-spike-latency.on` is there.

use std::{cell::RefCell, fs::File, io::Write};

thread_local! {
    static OUT: RefCell<Option<File>> = const { RefCell::new(None) };
    static PRESS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    static ON: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn dir() -> String {
    std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into())
}

fn on() -> bool {
    ON.get()
}

pub fn now_us() -> u64 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: clock_gettime writes the timespec it is given.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    ts.tv_sec as u64 * 1_000_000 + ts.tv_nsec as u64 / 1000
}

fn write(line: String) {
    OUT.with_borrow_mut(|out| {
        if out.is_none() {
            *out = File::options().create(true).append(true).open(format!("{}/isle-spike-latency.log", dir())).ok();
        }
        if let Some(f) = out {
            let _ = writeln!(f, "{line}");
        }
    });
}

pub fn press(button: u32) {
    ON.set(std::path::Path::new(&format!("{}/isle-spike-latency.on", dir())).exists());
    if !on() {
        return;
    }
    let t = now_us();
    PRESS.set(t);
    write(format!("{t} press {button}"));
}

/// Noted only within 500 ms of the last press.
pub fn note(what: &str, detail: impl std::fmt::Display) {
    if !on() {
        return;
    }
    let t = now_us();
    if t.saturating_sub(PRESS.get()) > 500_000 {
        return;
    }
    write(format!("{t} {what} {detail}"));
}

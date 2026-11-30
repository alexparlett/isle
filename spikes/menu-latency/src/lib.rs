//! Shared by the spike's binaries: the clock and log the compositor's probe also writes.

use std::{fs::File, io::Write};

pub fn now_us() -> u64 {
    let mut ts = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: clock_gettime writes the timespec it is given.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut ts) };
    ts.tv_sec as u64 * 1_000_000 + ts.tv_nsec as u64 / 1000
}

pub fn log(what: &str) {
    let dir = std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into());
    if let Ok(mut f) = File::options().create(true).append(true).open(format!("{dir}/isle-spike-latency.log")) {
        let _ = writeln!(f, "{} {what}", now_us());
    }
}

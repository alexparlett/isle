//! `isle-xembed`, the XEmbed tray: started when the X11 window manager is ready, started
//! again after it exits, and none of its windows drawn or hit.

use std::{
    io::Write,
    os::unix::process::CommandExt,
    process::{ChildStdin, Command, Stdio},
    time::{Duration, Instant},
};

use smithay::{
    reexports::calloop::timer::{TimeoutAction, Timer},
    xwayland::X11Surface,
};
use tracing::{info, warn};

use crate::state::State;

/// A run this long counts as healthy and clears the deaths before it.
const HEALTHY: Duration = Duration::from_secs(60);
/// How long after a tray item is asked for its context menu its window is waited for.
const POPUP_WAIT: Duration = Duration::from_millis(1500);

pub struct Bridge {
    pub pid: u32,
    started: Instant,
    /// Commands, one a line: `dismiss <window> <x> <y>`.
    stdin: Option<ChildStdin>,
}

/// A tray item's own menu, which the program draws itself: the next override-redirect X11
/// window mapped soon after the item was asked for it, drawn and hit over Control Centre.
pub struct TrayPopup {
    until: Instant,
    pub window: Option<X11Surface>,
}

impl State {
    pub fn start_xembed(&mut self) {
        if self.isle.xembed.is_some() || self.isle.xwm.is_none() {
            return;
        }
        let helper = crate::helpers::xembed();
        if !helper.available() {
            warn!(at = %helper.found.display(), "no isle-xembed: X11 tray icons are not shown");
            return;
        }
        let mut command = Command::new(helper.program());
        command
            .arg0("isle-xembed")
            .envs(crate::child_env::vars())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::inherit());
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(err) => {
                warn!("isle-xembed did not start: {err}");
                return;
            }
        };
        let pid = child.id();
        self.isle.xembed = Some(Bridge {
            pid,
            started: Instant::now(),
            stdin: child.stdin.take(),
        });
        info!(pid, "isle-xembed started");
        if let Some(to_loop) = self.isle.to_loop.clone() {
            std::thread::Builder::new()
                .name("isle-xembed".into())
                .spawn(move || {
                    let status = child.wait();
                    to_loop.post(move |state| state.xembed_exited(pid, status));
                })
                .ok();
        }
    }

    fn xembed_exited(&mut self, pid: u32, status: std::io::Result<std::process::ExitStatus>) {
        let Some(bridge) = self.isle.xembed.take_if(|b| b.pid == pid) else {
            return;
        };
        if bridge.started.elapsed() >= HEALTHY {
            self.isle.xembed_deaths = 0;
        }
        self.isle.xembed_deaths += 1;
        let wait = Duration::from_secs(1 << self.isle.xembed_deaths.min(5));
        warn!(pid, ?status, ?wait, "isle-xembed exited");
        let _ = self
            .isle
            .loop_handle
            .insert_source(Timer::from_duration(wait), |_, _, state| {
                state.start_xembed();
                TimeoutAction::Drop
            });
    }

    /// A tray item was asked for its context menu with Control Centre open.
    pub fn expect_tray_popup(&mut self) {
        self.isle.tray_popup = Some(TrayPopup {
            until: Instant::now() + POPUP_WAIT,
            window: None,
        });
    }

    /// Takes `window` as the tray item's menu when one is awaited.
    pub fn take_tray_popup(&mut self, window: &X11Surface) {
        let Some(popup) = self.isle.tray_popup.as_mut() else {
            return;
        };
        if popup.window.is_none() && Instant::now() <= popup.until && window.is_override_redirect()
        {
            popup.window = Some(window.clone());
        }
    }

    pub fn tray_popup(&self) -> Option<&X11Surface> {
        self.isle.tray_popup.as_ref()?.window.as_ref()
    }

    /// The tray item's menu went, chosen from or closed by the program: Control Centre
    /// goes with it.
    pub fn tray_popup_gone(&mut self, window: &X11Surface) {
        if self.tray_popup() == Some(window) {
            self.isle.tray_popup = None;
            self.close_control_centre();
        }
    }

    /// Closes the tray item's menu with a press outside it, sent through the bridge: the
    /// program never sees presses on Isle's own surfaces.
    pub fn dismiss_tray_popup(&mut self) {
        let Some(window) = self.isle.tray_popup.take().and_then(|p| p.window) else {
            return;
        };
        let at = window.geometry().loc;
        let line = format!("dismiss {} {} {}\n", window.window_id(), at.x - 1, at.y - 1);
        let sent = self
            .isle
            .xembed
            .as_mut()
            .and_then(|b| b.stdin.as_mut())
            .map(|stdin| {
                stdin
                    .write_all(line.as_bytes())
                    .and_then(|()| stdin.flush())
            });
        if !matches!(sent, Some(Ok(()))) {
            warn!(?sent, "a tray item's menu was not closed");
        }
    }

    /// Whether `window` is Wine's own tray: an untitled window of `explorer.exe /desktop`,
    /// which Wine maps when it finds no tray and leaves mapped when one comes back. Not
    /// drawn where Isle has the bridge, whose tray the icons dock with instead.
    pub fn is_wine_tray(&self, window: &X11Surface) -> bool {
        if !window.title().is_empty() || !crate::helpers::xembed().available() {
            return false;
        }
        window
            .pid()
            .and_then(|pid| std::fs::read(format!("/proc/{pid}/cmdline")).ok())
            .is_some_and(|cmdline| is_wine_desktop(&cmdline))
    }

    /// Whether `window` is one of the bridge's. Its windows carry no `_NET_WM_PID`, so the
    /// X server is asked which client made them.
    pub fn is_xembed(&self, window: &X11Surface) -> bool {
        let Some(bridge) = &self.isle.xembed else {
            return false;
        };
        let pid = window.pid().or_else(|| window.get_client_pid().ok());
        pid == Some(bridge.pid)
    }
}

/// Whether a `/proc` command line is Wine's desktop process, as Wine and Proton start it
/// outside a virtual desktop: `explorer.exe /desktop`, the program named by a Windows path.
fn is_wine_desktop(cmdline: &[u8]) -> bool {
    let mut args = cmdline.split(|b| *b == 0).filter(|a| !a.is_empty());
    let program = args.next().unwrap_or_default();
    let name = program
        .rsplit(|b| *b == b'\\' || *b == b'/')
        .next()
        .unwrap_or_default();
    name.eq_ignore_ascii_case(b"explorer.exe") && args.eq([b"/desktop".as_slice()])
}

#[cfg(test)]
mod tests {
    use super::is_wine_desktop;

    #[test]
    fn wines_desktop_process_is_known_by_its_command_line() {
        assert!(is_wine_desktop(
            b"C:\\windows\\system32\\explorer.exe\0/desktop\0"
        ));
        assert!(is_wine_desktop(b"explorer.exe\0/desktop\0"));
        assert!(!is_wine_desktop(
            b"C:\\windows\\explorer.exe\0/desktop=shell,1024x768\0"
        ));
        assert!(!is_wine_desktop(b"C:\\windows\\system32\\explorer.exe\0"));
        assert!(!is_wine_desktop(b"/usr/bin/explorer\0/desktop\0"));
    }
}

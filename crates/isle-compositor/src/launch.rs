//! Starting apps and opening links: each in a systemd scope of its own, with an activation
//! token so its first window takes focus (`p6-island-and-menus.md` choice 24).

use smithay::wayland::xdg_activation::XdgActivationTokenData;
use tracing::{info, warn};

use crate::state::State;

pub const MONITOR: &str = "io.github.alexparlett.Isle.Monitor";

impl State {
    /// Monitor, raised if it runs, on `resource` (its entry's `cpu` or `gpu` action) if given.
    pub fn open_monitor(&mut self, resource: Option<&str>) {
        self.launch(Launch::App {
            app: MONITOR.into(),
            action: resource.map(str::to_owned),
            uris: Vec::new(),
        });
    }
}

/// What to start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Launch {
    /// An app by desktop id, or one of its entry's actions, opening `uris`.
    App {
        app: String,
        action: Option<String>,
        uris: Vec<String>,
    },
    /// A link or file in the app that handles it, as Isle's lists say (`p15-files.md`
    /// choice 12): a file nothing opens by itself asks in Files' Open With.
    Open(String),
    /// A link or file through `xdg-open`, when Isle's lists name no app for it.
    XdgOpen(String),
    /// A shell command line, as Spotlight's Run gives it.
    Command(String),
    /// A Login Item, by its autostart entry.
    Item(Box<isle_apps::Entry>),
    /// An app brought back by session restore, told so by `ISLE_RESTORED=1`; its windows open
    /// behind unless it was in front.
    Restore { app: String, focus: bool },
}

/// What `entry` runs for `action`, and its activation when it is `DBusActivatable`; `None`
/// when it has nothing to run.
fn entry_argv(
    entry: &isle_apps::Entry,
    action: Option<&str>,
    uris: &[String],
    activate: &mut Option<Activation>,
) -> Option<Vec<String>> {
    let app = entry.id.as_str();
    if entry.dbus_activatable {
        *activate = Some(Activation {
            app: app.to_owned(),
            action: action.map(str::to_owned),
            uris: uris.to_vec(),
        });
    }
    let exec = match action {
        Some(id) => entry
            .actions
            .iter()
            .find(|a| a.id == id)
            .and_then(|a| a.exec.clone()),
        None => entry.exec.clone(),
    };
    let argv = exec.and_then(|exec| {
        let argv = isle_apps::exec::command(
            &exec,
            uris,
            &entry.name,
            entry.icon.as_deref(),
            &entry.path.to_string_lossy(),
        );
        if argv.is_none() {
            warn!(app, exec, "the entry's Exec line does not parse");
        }
        argv
    });
    match argv {
        Some(mut argv) => {
            if entry.terminal {
                argv.splice(0..0, ["xdg-terminal-exec".to_owned()]);
            }
            Some(argv)
        }
        None if activate.is_some() => Some(Vec::new()),
        None => {
            warn!(app, ?action, "the entry has nothing to run");
            None
        }
    }
}

/// Files' id, whose Open With is asked for a file nothing opens by itself.
const FILES: &str = "io.github.alexparlett.Isle.Files";

/// How `target` opens: in the app Isle's lists name, in Files' Open With, or through
/// `xdg-open` when Isle has nothing to say about it.
fn decide_open(target: &str, apps: &isle_apps::Index) -> Launch {
    use isle_apps::mimeapps::{self, Opening};
    let lists = mimeapps::read_lists();
    let path = match target.strip_prefix("file://") {
        Some(rest) => Some(std::path::PathBuf::from(percent_decode(rest))),
        None if target.starts_with('/') => Some(std::path::PathBuf::from(target)),
        None => None,
    };
    let Some(path) = path else {
        return match mimeapps::handler_for_url(target, &lists, apps) {
            Some(app) => Launch::App { app, action: None, uris: vec![target.to_owned()] },
            None => Launch::XdgOpen(target.to_owned()),
        };
    };
    let uri = format!("file://{}", path.display());
    match mimeapps::opening(&path, &lists, apps) {
        Opening::App(app) => Launch::App { app, action: None, uris: vec![uri] },
        Opening::Run(app) => Launch::App { app, action: None, uris: Vec::new() },
        Opening::Ask if apps.get(FILES).is_some() => Launch::App {
            app: FILES.into(),
            action: None,
            uris: vec![format!("isle-open-with:{uri}")],
        },
        Opening::Ask => Launch::XdgOpen(target.to_owned()),
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(b) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A unit name's part from `text`: what systemd allows, the rest as `_`.
pub fn unit_part(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect()
}

impl State {
    /// Starts `what`; false when there is nothing to start. An entry that is
    /// `DBusActivatable` is asked over the bus first and started by `Exec` only if that fails.
    pub fn launch(&mut self, what: Launch) -> bool {
        let mut activate = None;
        let (argv, name) = match &what {
            Launch::App { app, action, uris } => {
                let Some(entry) = self.isle.apps.get(app).cloned() else {
                    warn!(app, "no desktop entry to start");
                    return false;
                };
                match entry_argv(&entry, action.as_deref(), uris, &mut activate) {
                    Some(argv) => (argv, app.clone()),
                    None => return false,
                }
            }
            Launch::Restore { app, .. } => {
                let Some(entry) = self.isle.apps.get(app).cloned() else {
                    warn!(app, "no desktop entry to restore");
                    return false;
                };
                match entry_argv(&entry, None, &[], &mut activate) {
                    Some(argv) => (argv, app.clone()),
                    None => return false,
                }
            }
            Launch::Item(entry) => match entry_argv(entry, None, &[], &mut activate) {
                Some(argv) => (argv, entry.id.clone()),
                None => return false,
            },
            Launch::Open(target) => {
                // The lists and the file are read off the loop; the launch comes back to it.
                let (Some(runtime), apps, Some(to_loop)) = (self.isle.worker.clone(), self.isle.apps.clone(), self.isle.to_loop.clone()) else {
                    return false;
                };
                let target = target.clone();
                runtime.spawn(async move {
                    let decided = tokio::task::spawn_blocking(move || decide_open(&target, &apps)).await;
                    if let Ok(next) = decided {
                        to_loop.post(move |state| {
                            state.launch(next);
                        });
                    }
                });
                return true;
            }
            Launch::XdgOpen(target) => (vec!["xdg-open".into(), target.clone()], "xdg-open".into()),
            Launch::Command(line) => (vec!["sh".into(), "-c".into(), line.clone()], "run".into()),
        };

        let (token, _) = self
            .isle
            .xdg_activation_state
            .create_external_token(XdgActivationTokenData::default());
        let token = token.to_string();
        let restored = matches!(what, Launch::Restore { .. });
        if let Launch::Restore { focus: false, .. } = &what {
            self.isle
                .restore
                .quiet_tokens
                .push((token.clone(), std::time::Instant::now()));
        }
        let Some(runtime) = self.isle.worker.clone() else {
            return false;
        };
        let to_loop = self.isle.to_loop.clone();
        let scope_app = matches!(what, Launch::App { .. } | Launch::Item(_) | Launch::Restore { .. })
            .then(|| name.clone());
        let unit = format!(
            "app-isle-{}-{:08x}.scope",
            unit_part(&name),
            std::process::id() ^ rand_part()
        );
        info!(?argv, unit, "launching");
        // Started in the home folder, as from a terminal, whatever Isle's own folder is.
        let home = std::env::var_os("HOME")
            .map(std::path::PathBuf::from)
            .filter(|h| h.is_dir())
            .unwrap_or_else(|| "/".into());
        runtime.spawn(async move {
            if let Some(activation) = activate {
                match activation.call(&token).await {
                    Ok(()) => return,
                    Err(err) if argv.is_empty() => {
                        warn!(app = activation.app, "could not activate over D-Bus: {err}");
                        return;
                    }
                    Err(err) => warn!(
                        app = activation.app,
                        "could not activate over D-Bus, starting by Exec: {err}"
                    ),
                }
            }
            let mut envs = vec![
                ("XDG_ACTIVATION_TOKEN", token.clone()),
                ("DESKTOP_STARTUP_ID", token),
            ];
            if restored {
                envs.push(("ISLE_RESTORED", "1".to_owned()));
            }
            let mut scoped = tokio::process::Command::new("systemd-run");
            // SAFETY: `as_an_app` only calls setpriority and prctl.
            unsafe { scoped.pre_exec(crate::child_env::as_an_app) };
            let scoped = scoped
                .args([
                    "--user",
                    "--scope",
                    "--collect",
                    "--quiet",
                    "--unit",
                    &unit,
                    "--",
                ])
                .args(&argv)
                .envs(crate::child_env::vars())
                .envs(envs.clone())
                .current_dir(&home)
                .stdin(std::process::Stdio::null())
                .spawn();
            // systemd-run becomes the app once its scope exists; one that exits at once with
            // a failure found no user manager to ask, and the app runs as Isle's child.
            let failed = match scoped {
                Err(err) => Some(err.to_string()),
                Ok(mut child) => {
                    let pid = child.id();
                    match tokio::time::timeout(std::time::Duration::from_millis(300), child.wait())
                        .await
                    {
                        Ok(Ok(status)) if !status.success() => {
                            Some(format!("it exited with {status}"))
                        }
                        _ => {
                            // The scope is the app's from here, whatever it forks or execs.
                            let dir = pid.and_then(crate::processes::cgroup_of);
                            if let (Some(dir), Some(app), Some(to_loop)) = (dir, scope_app, to_loop)
                            {
                                if dir.ends_with(&unit) {
                                    let watch = dir.clone();
                                    to_loop.post(move |state| state.track_scope(app, dir));
                                    tokio::spawn(crate::processes::watch_scope(to_loop, watch));
                                }
                            }
                            None
                        }
                    }
                }
            };
            if let Some(err) = failed {
                warn!("systemd-run failed, starting directly: {err}");
                let mut direct = tokio::process::Command::new(&argv[0]);
                // SAFETY: `as_an_app` only calls setpriority and prctl.
                unsafe { direct.pre_exec(crate::child_env::as_an_app) };
                let direct = direct
                    .args(&argv[1..])
                    .envs(crate::child_env::vars())
                    .envs(envs)
                    .current_dir(&home)
                    .stdin(std::process::Stdio::null())
                    .spawn();
                if let Err(err) = direct {
                    warn!(?argv, "could not start: {err}");
                }
            }
        });
        true
    }
}

/// An `org.freedesktop.Application` call for a `DBusActivatable` entry.
struct Activation {
    app: String,
    action: Option<String>,
    uris: Vec<String>,
}

impl Activation {
    /// The object path the spec derives from the desktop id.
    fn path(&self) -> String {
        format!("/{}", self.app.replace('.', "/").replace('-', "_"))
    }

    async fn call(&self, token: &str) -> zbus::Result<()> {
        use std::collections::HashMap;
        use zvariant::Value;
        let conn = isle_bus::session().await?;
        let platform: HashMap<&str, Value> = HashMap::from([
            ("activation-token", Value::from(token)),
            ("desktop-startup-id", Value::from(token)),
        ]);
        let (dest, path, iface) = (
            self.app.as_str(),
            self.path(),
            "org.freedesktop.Application",
        );
        let call = async {
            match (&self.action, self.uris.is_empty()) {
                (Some(action), _) => {
                    let none: Vec<Value> = Vec::new();
                    conn.call_method(
                        Some(dest),
                        path.as_str(),
                        Some(iface),
                        "ActivateAction",
                        &(action, none, &platform),
                    )
                    .await
                }
                (None, false) => {
                    conn.call_method(
                        Some(dest),
                        path.as_str(),
                        Some(iface),
                        "Open",
                        &(&self.uris, &platform),
                    )
                    .await
                }
                (None, true) => {
                    conn.call_method(
                        Some(dest),
                        path.as_str(),
                        Some(iface),
                        "Activate",
                        &(&platform,),
                    )
                    .await
                }
            }
        };
        match tokio::time::timeout(std::time::Duration::from_secs(10), call).await {
            Ok(reply) => reply.map(|_| ()),
            Err(_) => Err(zbus::Error::Failure("no answer in ten seconds".into())),
        }
    }
}

fn rand_part() -> u32 {
    use std::hash::{BuildHasher, RandomState};
    RandomState::new().hash_one(std::time::Instant::now()) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activation_paths_follow_the_desktop_id() {
        let a = Activation {
            app: "org.gnome.Nautilus".into(),
            action: None,
            uris: Vec::new(),
        };
        assert_eq!(a.path(), "/org/gnome/Nautilus");
        let b = Activation {
            app: "org.example.my-app".into(),
            ..a
        };
        assert_eq!(b.path(), "/org/example/my_app");
    }

    #[test]
    fn unit_names_keep_only_what_systemd_allows() {
        assert_eq!(unit_part("org.mozilla.firefox"), "org.mozilla.firefox");
        assert_eq!(unit_part("kde-dolphin app"), "kde_dolphin_app");
    }
}

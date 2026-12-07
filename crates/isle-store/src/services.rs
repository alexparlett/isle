//! The background services an installed package ships, and starting one (B197).

use std::path::Path;
use std::process::Command;

/// A systemd unit a package ships that can be started at startup or at login.
#[derive(Clone, Debug, PartialEq)]
pub struct Service {
    pub unit: String,
    /// A user unit, started at login, rather than the system's, started at startup.
    pub user: bool,
    pub description: String,
    pub enabled: bool,
}

/// The units among a package's `files` that can be enabled: services, not templates, with an
/// `[Install]` section naming what wants them. `read` reads a file under the root.
pub fn shipped(files: &[String], read: impl Fn(&str) -> Option<String>) -> Vec<Service> {
    let mut out = Vec::new();
    for f in files {
        let (user, unit) = if let Some(u) = f.strip_prefix("usr/lib/systemd/user/") {
            (true, u)
        } else if let Some(u) = f.strip_prefix("usr/lib/systemd/system/") {
            (false, u)
        } else {
            continue;
        };
        if unit.contains('/') || unit.contains('@') || !unit.ends_with(".service") {
            continue;
        }
        let Some(text) = read(f) else { continue };
        let mut section = "";
        let mut description = String::new();
        let mut wanted = false;
        for line in text.lines().map(str::trim) {
            if line.starts_with('[') {
                section = line;
            } else if let Some((k, v)) = line.split_once('=') {
                match (section, k.trim()) {
                    ("[Unit]", "Description") => description = v.trim().to_string(),
                    ("[Install]", "WantedBy" | "RequiredBy") => wanted = true,
                    _ => {}
                }
            }
        }
        if wanted {
            out.push(Service {
                unit: unit.to_string(),
                user,
                description,
                enabled: false,
            });
        }
    }
    out
}

fn systemctl(user: bool) -> Command {
    let mut c = Command::new("systemctl");
    if user {
        c.arg("--user");
    }
    c
}

/// The services `package` ships on this computer, each with whether it is enabled.
pub fn here(package: &str) -> Vec<Service> {
    let root = Path::new("/");
    let Some((_, dir)) = isle_catalog::system::local_packages(root)
        .into_iter()
        .find(|(n, _)| n == package)
    else {
        return Vec::new();
    };
    let files = isle_catalog::system::files_of(&dir);
    let mut found = shipped(&files, |f| std::fs::read_to_string(root.join(f)).ok());
    for s in &mut found {
        // `is-enabled` exits 0 for enabled, static, alias and the like: anything but disabled.
        s.enabled = systemctl(s.user)
            .args(["is-enabled", "--quiet", &s.unit])
            .status()
            .is_ok_and(|st| st.success());
    }
    found
}

/// Enables a service and starts it; a system one asks for the password through polkit.
pub fn start(unit: &str, user: bool) -> Result<(), String> {
    let out = systemctl(user)
        .args(["enable", "--now", unit])
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(())
    } else {
        let why = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if why.is_empty() {
            format!("{unit} couldn't be started.")
        } else {
            why
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_services_a_package_ships_that_can_be_enabled() {
        let files: Vec<String> = [
            "usr/bin/lact",
            "usr/lib/systemd/system/lactd.service",
            "usr/lib/systemd/system/lact-helper.service",
            "usr/lib/systemd/system/lact@.service",
            "usr/lib/systemd/user/sunshine.service",
            "usr/lib/systemd/system/lact.timer",
        ]
        .map(String::from)
        .into();
        let units = |f: &str| {
            Some(match f {
                "usr/lib/systemd/system/lactd.service" => {
                    "[Unit]\nDescription=AMDGPU Control Daemon\n[Service]\nExecStart=/usr/bin/lact daemon\n[Install]\nWantedBy=multi-user.target\n"
                }
                "usr/lib/systemd/user/sunshine.service" => {
                    "[Unit]\nDescription=Self-hosted game stream host\n[Install]\nWantedBy=xdg-desktop-autostart.target\n"
                }
                _ => "[Unit]\nDescription=Started by another\n[Service]\nType=oneshot\n",
            }
            .to_string())
        };
        let got = shipped(&files, units);
        assert_eq!(
            got.iter()
                .map(|s| (s.unit.as_str(), s.user, s.description.as_str()))
                .collect::<Vec<_>>(),
            [
                ("lactd.service", false, "AMDGPU Control Daemon"),
                ("sunshine.service", true, "Self-hosted game stream host"),
            ]
        );
    }
}

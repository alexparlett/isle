//! AUR builds of exactly the commits Store reviewed (B189).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::{Deserialize, Serialize};

/// An AUR package base at the commit that was reviewed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pin {
    pub base: String,
    pub commit: String,
}

impl Pin {
    /// `base=commit`, with the base a package name and the commit a full SHA-1.
    pub fn parse(word: &str) -> Option<Pin> {
        let (base, commit) = word.split_once('=')?;
        (plain_name(base)
            && commit.len() == 40
            && commit
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()))
        .then(|| Pin {
            base: base.to_string(),
            commit: commit.to_string(),
        })
    }

    pub fn word(&self) -> String {
        format!("{}={}", self.base, self.commit)
    }
}

/// A name pacman and the AUR accept, which also never reads as an option or leaves its folder.
pub fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(['-', '.'])
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"@._+-".contains(&b))
}

/// `base=commit,base=commit`, dependencies first; `None` if any is not a pin.
pub fn parse_pins(words: &str) -> Option<Vec<Pin>> {
    words.split(',').map(Pin::parse).collect()
}

pub fn pins_word(pins: &[Pin]) -> String {
    pins.iter().map(Pin::word).collect::<Vec<_>>().join(",")
}

/// Where Store keeps a git checkout of each AUR package base it reviewed: `ISLE_AUR_CHECKOUTS`,
/// else `isle/store/aur` in the user's cache.
pub fn checkouts() -> PathBuf {
    if let Some(dir) = std::env::var_os("ISLE_AUR_CHECKOUTS") {
        return dir.into();
    }
    std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_default()
        .join("isle/store/aur")
}

/// git with nothing from the checkout able to run: no hooks, no filters, no external diff.
pub fn git(dir: &Path) -> Command {
    let mut c = Command::new("git");
    c.arg("-C")
        .arg(dir)
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "core.fsmonitor=false",
        ])
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("LC_ALL", "C")
        .stdin(Stdio::null());
    c
}

/// Puts each pinned checkout's work tree at its commit and returns the folders, in order.
pub fn check_out(root: &Path, pins: &[Pin]) -> Result<Vec<PathBuf>, String> {
    if pins.is_empty() {
        return Err("Nothing from the AUR was reviewed for this run.".into());
    }
    pins.iter()
        .map(|pin| {
            let dir = root.join(&pin.base);
            let ok = |args: &[&str]| {
                git(&dir)
                    .args(args)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .is_ok_and(|s| s.success())
            };
            if !ok(&["cat-file", "-e", &format!("{}^{{commit}}", pin.commit)]) {
                return Err(format!(
                    "{} wasn't reviewed in Store at this version.",
                    pin.base
                ));
            }
            if !ok(&["checkout", "-q", "--force", "--detach", &pin.commit]) {
                return Err(format!(
                    "{} couldn't be set to the version that was reviewed.",
                    pin.base
                ));
            }
            Ok(dir)
        })
        .collect()
}

/// The PKGBUILD repository a run's paru builds from, which holds only what was reviewed.
pub const REPO: &str = "isle-reviewed";

/// The package names a PKGBUILD folder builds, from its `.SRCINFO`.
pub fn names(dir: &Path) -> Vec<String> {
    std::fs::read_to_string(dir.join(".SRCINFO"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.trim().strip_prefix("pkgname = "))
        .map(str::to_owned)
        .collect()
}

fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let (name, kind) = (entry.file_name(), entry.file_type()?);
        let dest = to.join(&name);
        if kind.is_symlink() {
            std::os::unix::fs::symlink(std::fs::read_link(entry.path())?, dest)?;
        } else if kind.is_dir() {
            if name != ".git" {
                copy_tree(&entry.path(), &dest)?;
            }
        } else {
            std::fs::copy(entry.path(), dest)?;
        }
    }
    Ok(())
}

/// Copies the pinned checkouts into a PKGBUILD repository under `build`, which paru reads
/// through the config this returns. paru does not follow a folder linked into the repository.
pub fn prepare(build: &Path, dirs: &[PathBuf]) -> Result<PathBuf, String> {
    let failed = |e: std::io::Error| format!("Couldn't prepare the build: {e}.");
    let _ = std::fs::remove_dir_all(build);
    let repo = build.join("repo");
    for dir in dirs {
        copy_tree(dir, &repo.join(dir.file_name().unwrap_or_default())).map_err(failed)?;
    }
    let conf = build.join("paru.conf");
    std::fs::write(
        &conf,
        format!("[{REPO}]\nPath = {}\nSkipReview\n", repo.display()),
    )
    .map_err(failed)?;
    Ok(conf)
}

/// What a run installs from the reviewed repository: the package it names, else those of the
/// pinned bases already installed. Anything else paru builds for them is a dependency.
pub fn targets(
    named: Option<&str>,
    dirs: &[PathBuf],
    installed: impl Fn(&str) -> bool,
) -> Vec<String> {
    match named {
        Some(name) => vec![name.to_string()],
        None => dirs
            .iter()
            .flat_map(|d| names(d))
            .filter(|n| installed(n))
            .collect(),
    }
}

/// paru installing `targets` from the reviewed repository alone, with the AUR at an address that
/// cannot be reached, so a dependency nobody reviewed stops the run instead of being fetched.
pub fn build_argv(paru: std::ffi::OsString, targets: &[String]) -> Vec<std::ffi::OsString> {
    let words = [
        "-S",
        "--mode=pkgbuilds",
        "--noconfirm",
        "--skipreview",
        "--noprogressbar",
        "--sudo",
        "pkexec",
        "--aururl",
        "http://127.0.0.1:1",
        "--aurrpcurl",
        "http://127.0.0.1:1/rpc",
    ];
    std::iter::once(paru)
        .chain(words.iter().map(Into::into))
        .chain(targets.iter().map(|t| format!("{REPO}/{t}").into()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: &str = "0123456789abcdef0123456789abcdef01234567";

    #[test]
    fn pins_by_word() {
        let pins = parse_pins(&format!("libfoo={C},obs-vkcapture={C}")).unwrap();
        assert_eq!(pins.len(), 2);
        assert_eq!(pins[0].base, "libfoo");
        assert_eq!(pins_word(&pins), format!("libfoo={C},obs-vkcapture={C}"));
        for bad in [
            "libfoo".to_string(),
            format!("libfoo={}", &C[..12]),
            format!("../x={C}"),
            format!("-x={C}"),
            format!("Foo={C}"),
            format!("a b={C}"),
            format!("libfoo={}", C.to_uppercase()),
        ] {
            assert_eq!(Pin::parse(&bad), None, "{bad}");
        }
    }

    #[test]
    fn a_checkout_is_put_at_its_pinned_commit() {
        let root = std::env::temp_dir().join(format!("isle-aur-pin-{}", std::process::id()));
        let dir = root.join("demo");
        std::fs::create_dir_all(&dir).unwrap();
        let run = |args: &[&str]| {
            let out = Command::new("git")
                .args(args)
                .current_dir(&dir)
                .env("GIT_AUTHOR_NAME", "t")
                .env("GIT_AUTHOR_EMAIL", "t@t")
                .env("GIT_COMMITTER_NAME", "t")
                .env("GIT_COMMITTER_EMAIL", "t@t")
                .output()
                .unwrap();
            assert!(out.status.success(), "{args:?}");
            String::from_utf8(out.stdout).unwrap().trim().to_string()
        };
        run(&["init", "-q"]);
        std::fs::write(dir.join("PKGBUILD"), "pkgver=1\n").unwrap();
        run(&["add", "."]);
        run(&["commit", "-qm", "one"]);
        let first = run(&["rev-parse", "HEAD"]);
        std::fs::write(dir.join("PKGBUILD"), "pkgver=2\n").unwrap();
        run(&["commit", "-qam", "two"]);
        // A later change left in the work tree is undone too.
        std::fs::write(dir.join("PKGBUILD"), "pkgver=3\n").unwrap();

        let pin = Pin {
            base: "demo".into(),
            commit: first,
        };
        assert_eq!(
            check_out(&root, &[pin]).unwrap(),
            std::slice::from_ref(&dir)
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("PKGBUILD")).unwrap(),
            "pkgver=1\n"
        );

        let unknown = Pin {
            base: "demo".into(),
            commit: C.into(),
        };
        assert!(
            check_out(&root, &[unknown])
                .unwrap_err()
                .contains("wasn't reviewed")
        );
        let missing = Pin {
            base: "gone".into(),
            commit: C.into(),
        };
        assert!(check_out(&root, &[missing]).is_err());
        assert!(check_out(&root, &[]).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn paru_installs_only_from_the_reviewed_repository() {
        let argv = build_argv("paru".into(), &["app".into()]);
        let words: Vec<String> = argv
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(words[..3], ["paru", "-S", "--mode=pkgbuilds"]);
        assert_eq!(words.last().unwrap(), "isle-reviewed/app");
        let at = words.iter().position(|w| w == "--aururl").unwrap();
        assert!(words[at + 1].starts_with("http://127.0.0.1:"));
    }

    #[test]
    fn the_repository_holds_copies_without_git() {
        let root = std::env::temp_dir().join(format!("isle-aur-prep-{}", std::process::id()));
        let (a, b) = (root.join("c/libfoo"), root.join("c/app"));
        for (dir, names) in [
            (&a, "pkgname = libfoo\n"),
            (&b, "pkgname = app\n\npkgname = app-extra\n"),
        ] {
            std::fs::create_dir_all(dir.join(".git")).unwrap();
            std::fs::write(dir.join(".SRCINFO"), format!("pkgbase = x\n\t{names}")).unwrap();
        }
        let conf = prepare(&root.join("build"), &[a.clone(), b.clone()]).unwrap();
        let text = std::fs::read_to_string(conf).unwrap();
        assert!(text.starts_with("[isle-reviewed]\nPath = "), "{text}");
        assert!(root.join("build/repo/app/.SRCINFO").is_file());
        assert!(!root.join("build/repo/app/.git").exists());
        assert_eq!(names(&b), ["app", "app-extra"]);
        // An update installs the packages it updates; what they newly need comes as dependencies.
        let dirs = [a, b];
        assert_eq!(targets(None, &dirs, |n| n == "app"), ["app"]);
        assert_eq!(targets(Some("app-extra"), &dirs, |_| false), ["app-extra"]);
        std::fs::remove_dir_all(root).unwrap();
    }
}

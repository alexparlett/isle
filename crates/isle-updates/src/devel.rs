//! Updates for the AUR's `-git` packages, whose version only moves when they are rebuilt.

use std::path::Path;
use std::time::Duration;

use crate::check::{Pending, Source, parse_ls_remote};

/// The first git source of a `.SRCINFO`: its URL and the branch it follows, or `None` when it is
/// pinned to a tag or commit, which never moves.
pub fn git_source(srcinfo: &str) -> Option<(String, Option<String>)> {
    srcinfo.lines().find_map(|l| {
        let (key, value) = l.trim().split_once(" = ")?;
        if key != "source" && !key.starts_with("source_") {
            return None;
        }
        let url = value.split_once("::").map_or(value, |(_, u)| u);
        let url = url.strip_prefix("git+")?;
        let (url, fragment) = url
            .split_once('#')
            .map_or((url, None), |(u, f)| (u, Some(f)));
        let url = url.split('?').next().unwrap_or(url).to_string();
        match fragment {
            None => Some((url, None)),
            Some(f) => match f.split_once('=') {
                Some(("branch", b)) => Some((url, Some(b.to_string()))),
                _ => None,
            },
        }
    })
}

/// The commit a VCS version was built from: `r12.gabc1234`, `1.2.r12.gabc1234`, or the bare
/// hash some packages put after the count, `1.2.r12.abc1234`.
pub fn built_commit(version: &str) -> Option<&str> {
    if let Some(hash) = crate::check::version_commit(version) {
        return Some(hash);
    }
    let ver = version.rsplit_once('-').map_or(version, |(v, _)| v);
    let mut tokens = ver.rsplit('.');
    let (last, count) = (tokens.next()?, tokens.next()?);
    let counted = count
        .strip_prefix('r')
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    (counted && last.len() >= 7 && last.bytes().all(|b| b.is_ascii_hexdigit())).then_some(last)
}

/// The package base an installed package was built from, from pacman's local database.
pub fn base_of(root: &Path, name: &str, version: &str) -> String {
    std::fs::read_to_string(root.join(format!("var/lib/pacman/local/{name}-{version}/desc")))
        .ok()
        .and_then(|desc| {
            let mut lines = desc.lines();
            lines.by_ref().find(|l| *l == "%BASE%")?;
            lines.next().map(str::to_owned)
        })
        .unwrap_or_else(|| name.to_string())
}

async fn run(program: &str, args: &[&str]) -> Option<String> {
    let child = tokio::process::Command::new(program)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .kill_on_drop(true)
        .output();
    let out = tokio::time::timeout(Duration::from_secs(20), child)
        .await
        .ok()?
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Each installed `-git` package from the AUR (`installed`: name and version) whose source
/// has commits past the one it was built from. One that can't be looked at is left out.
pub async fn updates(root: &Path, installed: &[(String, String)], skip: &[String]) -> Vec<Pending> {
    let srcinfo_url = std::env::var("ISLE_AUR_SRCINFO_URL")
        .unwrap_or_else(|_| "https://aur.archlinux.org/cgit/aur.git/plain/.SRCINFO?h=".into());
    let mut out = Vec::new();
    for (name, version) in installed {
        if !name.ends_with("-git") || skip.contains(name) || name == crate::ISLE_PACKAGE {
            continue;
        }
        let Some(built) = built_commit(version) else {
            continue;
        };
        let base = base_of(root, name, version);
        let Some(srcinfo) = run(
            "curl",
            &["-sSf", "-m", "15", &format!("{srcinfo_url}{base}")],
        )
        .await
        else {
            continue;
        };
        let Some((url, branch)) = git_source(&srcinfo) else {
            continue;
        };
        let refspec = branch
            .as_deref()
            .map_or("HEAD".to_string(), |b| format!("refs/heads/{b}"));
        let Some(listed) = run("git", &["ls-remote", "--", &url, &refspec]).await else {
            continue;
        };
        let Some(remote) = parse_ls_remote(&listed, branch.as_deref()) else {
            continue;
        };
        if remote.starts_with(built) {
            continue;
        }
        out.push(Pending {
            name: name.clone(),
            from: version.clone(),
            to: format!("latest commit {}", &remote[..remote.len().min(9)]),
            source: Source::Aur,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_srcinfo_s_git_source() {
        let s = "pkgbase = foo-git\n\tpkgver = r1.gabc\n\tsource = foo::git+https://github.com/o/foo.git#branch=next\n\tsource = foo.desktop\n";
        assert_eq!(
            git_source(s),
            Some(("https://github.com/o/foo.git".into(), Some("next".into())))
        );
        let s = "\tsource = git+https://gitlab.com/o/bar.git\n";
        assert_eq!(
            git_source(s),
            Some(("https://gitlab.com/o/bar.git".into(), None))
        );
        assert_eq!(
            git_source("\tsource = git+https://x.org/y.git#tag=v1\n"),
            None
        );
        assert_eq!(git_source("\tsource = https://x.org/y.tar.gz\n"), None);
        let s = "\tsource_x86_64 = baz::git+https://x.org/baz.git?signed#branch=main\n";
        assert_eq!(
            git_source(s),
            Some(("https://x.org/baz.git".into(), Some("main".into())))
        );
    }

    #[test]
    fn the_commit_a_version_was_built_from() {
        assert_eq!(built_commit("2.3.0.r280.g41afe0e-1"), Some("41afe0e"));
        assert_eq!(built_commit("1:0.1.0.r1670.3d7052f-1"), Some("3d7052f"));
        assert_eq!(built_commit("r96.cb5829e-1"), Some("cb5829e"));
        assert_eq!(built_commit("1.5.1-2"), None);
        assert_eq!(built_commit("20261201-1"), None);
    }

    #[tokio::test]
    async fn a_source_past_the_built_commit_is_an_update() {
        let dir = std::env::temp_dir().join(format!("isle-devel-{}", std::process::id()));
        let src = dir.join("src");
        std::fs::create_dir_all(&src).unwrap();
        let git = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .args(args)
                .current_dir(&src)
                .env("GIT_AUTHOR_NAME", "t")
                .env("GIT_AUTHOR_EMAIL", "t@t")
                .env("GIT_COMMITTER_NAME", "t")
                .env("GIT_COMMITTER_EMAIL", "t@t")
                .output()
                .unwrap();
            assert!(out.status.success());
            String::from_utf8(out.stdout).unwrap().trim().to_string()
        };
        git(&["init", "-q", "-b", "main"]);
        std::fs::write(src.join("f"), "1").unwrap();
        git(&["add", "f"]);
        git(&["commit", "-qm", "one"]);
        let first = git(&["rev-parse", "--short=7", "HEAD"]);
        // The AUR's .SRCINFO for the base, served from a file.
        let aur = dir.join("aur");
        std::fs::create_dir_all(&aur).unwrap();
        std::fs::write(
            aur.join("foo-git"),
            format!(
                "pkgbase = foo-git\n\tsource = git+file://{}#branch=main\n",
                src.display()
            ),
        )
        .unwrap();
        // SAFETY: no other test in this crate reads this variable.
        unsafe { std::env::set_var("ISLE_AUR_SRCINFO_URL", format!("file://{}/", aur.display())) };
        let installed = vec![
            ("foo-git".to_string(), format!("r1.g{first}-1")),
            ("plain".to_string(), "1.0-1".to_string()),
        ];
        assert!(updates(&dir, &installed, &[]).await.is_empty());
        std::fs::write(src.join("f"), "2").unwrap();
        git(&["commit", "-qam", "two"]);
        let got = updates(&dir, &installed, &[]).await;
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].name, "foo-git");
        assert!(got[0].to.starts_with("latest commit "), "{:?}", got[0]);
        // One the AUR already lists as newer is not listed twice.
        assert!(
            updates(&dir, &installed, &["foo-git".into()])
                .await
                .is_empty()
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}

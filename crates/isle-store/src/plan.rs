//! What Get brings and Remove takes, said before the password (`p14e-store.md` choices 9–11).

use std::collections::HashSet;
use std::process::Command;

use isle_catalog::catalogue::{Kind, Offer};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Package {
    pub name: String,
    pub version: String,
    /// Download size in bytes, when known.
    pub size: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    /// Every package the run touches, the app's own first.
    pub packages: Vec<Package>,
    /// Why it cannot be done: the packages that need it, or the command's own words.
    pub refused: Option<String>,
    /// Optional extras: a package and what it adds.
    pub extras: Vec<(String, String)>,
    /// The extras no repository has, which only the AUR builds.
    pub extras_from_aur: HashSet<String>,
    pub note: Option<String>,
    /// The scripts of the AUR packages it builds, or what changed in them, read before.
    pub scripts: Vec<Script>,
    /// The AUR checkouts reviewed, dependencies first: all an AUR run builds.
    pub pins: Vec<isle_updates::Pin>,
    /// Installed packages the run removes, each with the new package that conflicts with it.
    pub replaces: Vec<(String, String)>,
}

/// A package's name with the names it provides and conflicts with, versions dropped.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Claims {
    pub name: String,
    pub provides: Vec<String>,
    pub conflicts: Vec<String>,
}

/// A script an AUR build runs, with the lines that deserve a closer look.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Script {
    pub name: String,
    pub text: String,
    pub flags: Vec<Flag>,
}

/// A line of a script and why it is worth a look; `line` counts from 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Flag {
    pub line: usize,
    pub why: &'static str,
    pub level: crate::scan::Level,
}

/// The lines of a PKGBUILD that deserve a closer look ([`crate::scan`]).
pub fn review(text: &str) -> Vec<Flag> {
    crate::scan::lines(text, true)
}

/// The install script a PKGBUILD names, with `$pkgname` filled in.
pub fn install_script(pkgbuild: &str, pkgname: &str) -> Option<String> {
    let line = pkgbuild.lines().find(|l| l.trim_start().starts_with("install="))?;
    let value = line.trim_start()["install=".len()..]
        .trim()
        .trim_matches(['"', '\'']);
    let name = value
        .replace("${pkgname}", pkgname)
        .replace("$pkgname", pkgname);
    (!name.is_empty() && !name.contains('$') && !name.contains('/')).then_some(name)
}

impl Plan {
    pub fn total(&self) -> u64 {
        self.packages.iter().filter_map(|p| p.size).sum()
    }

    /// The packages besides the app's own.
    pub fn others(&self, own: &str) -> usize {
        self.packages.iter().filter(|p| p.name != own).count()
    }

    /// `part` as this plan runs it: removing what it conflicts with, which the plan shows, and
    /// building only the AUR checkouts it reviewed.
    pub fn run_part(&self, part: String) -> String {
        let part = match part.strip_prefix("install:").and_then(|rest| rest.split_once(':')) {
            Some((catalogue, id)) if !self.replaces.is_empty() => format!("install:{catalogue}+replace:{id}"),
            _ => part,
        };
        if self.pins.is_empty() {
            part
        } else {
            format!("{part};{}", isle_updates::aur::pins_word(&self.pins))
        }
    }
}

/// `pacman --print --print-format '%n %v %s'`: a package per line.
pub fn parse_print(out: &str) -> Vec<Package> {
    out.lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            let name = f.next()?.to_string();
            let version = f.next().unwrap_or_default().to_string();
            Some(Package {
                name,
                version,
                size: f.next().and_then(|s| s.parse().ok()),
            })
        })
        .collect()
}

/// The packages a removal would break, from pacman's
/// `:: removing X breaks dependency 'X' required by Y` lines.
pub fn parse_breaks(err: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for l in err.lines() {
        if let Some((_, by)) = l.split_once(" required by ") {
            let by = by.trim().to_string();
            if !out.contains(&by) {
                out.push(by);
            }
        }
    }
    out
}

/// `pacman -Si`'s Optional Deps: `name: what it adds`, continued on indented lines.
pub fn parse_optdepends(info: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut inside = false;
    for l in info.lines() {
        let entry = if let Some(rest) = l.strip_prefix("Optional Deps") {
            inside = true;
            rest.trim_start().trim_start_matches(':').trim()
        } else if inside && l.starts_with(char::is_whitespace) {
            l.trim()
        } else {
            inside = false;
            continue;
        };
        if entry == "None" || entry.is_empty() {
            continue;
        }
        let (name, why) = entry.split_once(": ").unwrap_or((entry, ""));
        let name = name.split(['>', '<', '=']).next().unwrap_or(name).to_string();
        let why = why.trim_end_matches("[installed]").trim().to_string();
        out.push((name, why));
    }
    out
}

/// `flatpak remote-info`'s download size and runtime.
pub fn parse_remote_info(out: &str) -> (Option<u64>, Option<String>) {
    let mut size = None;
    let mut runtime = None;
    for l in out.lines() {
        let Some((key, value)) = l.split_once(':') else {
            continue;
        };
        match key.trim() {
            "Download" | "Download Size" => size = parse_size(value.trim()),
            "Runtime" => runtime = Some(value.trim().to_string()),
            _ => {}
        }
    }
    (size, runtime)
}

/// `123.4 MB`, `1.2 GB`, `900 kB`, as flatpak writes them.
fn parse_size(s: &str) -> Option<u64> {
    let (n, unit) = s.split_once(char::is_whitespace)?;
    let n: f64 = n.replace('\u{a0}', "").parse().ok()?;
    let scale = match unit.trim() {
        "bytes" | "B" => 1.,
        "kB" => 1e3,
        "MB" => 1e6,
        "GB" => 1e9,
        _ => return None,
    };
    Some((n * scale) as u64)
}

pub fn size(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1e9 {
        format!("{:.1} GB", b / 1e9)
    } else if b >= 1e6 {
        format!("{:.0} MB", b / 1e6)
    } else {
        format!("{:.0} KB", (b / 1e3).max(1.))
    }
}

fn run(program: &str, args: &[&str]) -> Option<(bool, String, String)> {
    let out = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    Some((
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    ))
}

/// Of `deps`, those nothing installed provides (`pacman -T`).
pub(crate) fn missing(deps: &[String]) -> Vec<String> {
    if deps.is_empty() {
        return Vec::new();
    }
    let args: Vec<&str> = std::iter::once("-T")
        .chain(deps.iter().map(String::as_str))
        .collect();
    run("pacman", &args)
        .map(|(_, out, _)| out.lines().map(str::to_owned).collect())
        .unwrap_or_default()
}

/// `pacman -Si`'s blocks, one per package.
pub fn parse_claims(info: &str) -> Vec<Claims> {
    let names = |block: &str, field: &str| -> Vec<String> {
        info_field(block, field)
            .iter()
            .filter(|w| *w != "None")
            .map(|w| bare_name(w).to_owned())
            .collect()
    };
    info.split("\n\n")
        .filter_map(|block| {
            let name = info_field(block, "Name").into_iter().next()?;
            Some(Claims {
                name,
                provides: names(block, "Provides"),
                conflicts: names(block, "Conflicts With"),
            })
        })
        .collect()
}

/// An installed package's `desc` in pacman's local database.
pub fn parse_desc(desc: &str) -> Claims {
    let mut c = Claims::default();
    let mut section = "";
    for line in desc.lines() {
        if line.starts_with('%') && line.ends_with('%') {
            section = line;
            continue;
        }
        if line.is_empty() {
            continue;
        }
        match section {
            "%NAME%" => c.name = line.to_owned(),
            "%PROVIDES%" => c.provides.push(bare_name(line).to_owned()),
            "%CONFLICTS%" => c.conflicts.push(bare_name(line).to_owned()),
            _ => {}
        }
    }
    c
}

/// Every installed package's claims, from the local database under `root`.
pub fn installed_claims(root: &std::path::Path) -> Vec<Claims> {
    std::fs::read_dir(root.join("var/lib/pacman/local"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| std::fs::read_to_string(e.path().join("desc")).ok())
        .map(|d| parse_desc(&d))
        .collect()
}

/// The installed packages installing `new` removes, each with the new package it conflicts with:
/// either names the other, by name or by what it provides. One being updated is not removed.
pub fn replaced(new: &[Claims], installed: &[Claims]) -> Vec<(String, String)> {
    let names = |c: &Claims| -> Vec<String> {
        std::iter::once(c.name.clone()).chain(c.provides.iter().cloned()).collect()
    };
    let mut out = Vec::new();
    for old in installed.iter().filter(|o| !new.iter().any(|n| n.name == o.name)) {
        for n in new {
            let hits = |a: &Claims, b: &Claims| a.conflicts.iter().any(|c| names(b).contains(c));
            if (hits(n, old) || hits(old, n)) && !out.iter().any(|(o, _): &(String, String)| *o == old.name) {
                out.push((old.name.clone(), n.name.clone()));
            }
        }
    }
    out
}

/// A dependency's name without its version: `obs-studio>=28` is `obs-studio`.
pub(crate) fn bare_name(dep: &str) -> &str {
    dep.split(['>', '<', '=']).next().unwrap_or(dep)
}

pub(crate) fn in_repos(name: &str) -> bool {
    run("pacman", &["-Sp", "--print-format", "%n", name]).is_some_and(|(ok, _, _)| ok)
}

/// What installing `names` from the repositories brings, with what they need and their sizes.
pub(crate) fn resolve_in_repos(names: &[String]) -> Vec<Package> {
    if names.is_empty() {
        return Vec::new();
    }
    let args: Vec<&str> = ["-S", "--print", "--print-format", "%n %v %s"]
        .into_iter()
        .chain(names.iter().map(String::as_str))
        .collect();
    match run("pacman", &args) {
        Some((true, printed, _)) => parse_print(&printed),
        _ => Vec::new(),
    }
}

/// What installing `packages` from the repositories removes on this computer.
fn repo_replaces(packages: &[Package]) -> Vec<(String, String)> {
    let args: Vec<&str> = std::iter::once("-Si").chain(packages.iter().map(|p| p.name.as_str())).collect();
    let Some((_, info, _)) = run("pacman", &args) else { return Vec::new() };
    replaced(&parse_claims(&info), &installed_claims(std::path::Path::new("/")))
}

fn pacman_get(package: &str) -> Plan {
    let mut plan = Plan::default();
    match run(
        "pacman",
        &["-S", "--print", "--print-format", "%n %v %s", package],
    ) {
        Some((true, out, _)) => {
            let mut packages = parse_print(&out);
            if let Some(i) = packages.iter().position(|p| p.name == package) {
                let own = packages.remove(i);
                packages.insert(0, own);
            }
            plan.packages = packages;
            plan.replaces = repo_replaces(&plan.packages);
            let core = core_here();
            if let Some((old, new)) = plan.replaces.iter().find(|(old, _)| core.contains(old)) {
                plan.refused = Some(format!("{new} would replace {old}, which the system needs."));
            }
        }
        Some((false, _, err)) => plan.refused = Some(err.trim().to_string()),
        None => plan.refused = Some("pacman could not be run.".into()),
    }
    if let Some((true, info, _)) = run("pacman", &["-Si", package]) {
        let extras = parse_optdepends(&info);
        let names: Vec<String> = extras.iter().map(|(n, _)| n.clone()).collect();
        let wanted: HashSet<String> = missing(&names).into_iter().collect();
        plan.extras = extras
            .into_iter()
            .filter(|(n, _)| wanted.contains(n))
            .collect();
    }
    plan
}

/// What getting `targets` from the AUR, or updating them from the versions in `installed`,
/// brings: read from checkouts of their repositories off the async threads.
pub async fn aur(targets: Vec<String>, installed: std::collections::HashMap<String, String>) -> Plan {
    let runtime = tokio::runtime::Handle::current();
    tokio::task::spawn_blocking(move || crate::aur::review(&crate::aur::Here { runtime }, &targets, &installed))
        .await
        .unwrap_or_else(|e| Plan {
            refused: Some(e.to_string()),
            ..Plan::default()
        })
}

fn flathub_get(app: &str) -> Plan {
    let mut plan = Plan::default();
    let Some((ok, out, err)) = run("flatpak", &["remote-info", isle_updates::flathub_installation(), "flathub", app]) else {
        plan.refused = Some("Flatpak is not installed. Install the flatpak package from System first.".into());
        return plan;
    };
    if !ok {
        plan.refused = Some(err.trim().to_string());
        return plan;
    }
    let (size, runtime) = parse_remote_info(&out);
    plan.packages.push(Package {
        name: app.to_string(),
        version: String::new(),
        size,
    });
    if let Some(runtime) = runtime {
        let have = run("flatpak", &["info", &runtime]).is_some_and(|(ok, _, _)| ok);
        if !have {
            let (size, _) = run("flatpak", &["remote-info", isle_updates::flathub_installation(), "flathub", &runtime])
                .map(|(_, out, _)| parse_remote_info(&out))
                .unwrap_or_default();
            // `org.gnome.Platform/x86_64/50`: the runtime and its version.
            let mut parts = runtime.split('/');
            let (name, version) = (parts.next().unwrap_or_default(), parts.nth(1).unwrap_or_default());
            plan.packages.push(Package {
                name: name.to_string(),
                version: version.to_string(),
                size,
            });
        }
    }
    plan
}

/// What getting `offer` brings.
pub async fn get(offer: Offer) -> Plan {
    match offer.kind {
        Kind::Aur => aur(vec![offer.install], Default::default()).await,
        Kind::Cachyos => tokio::task::spawn_blocking(move || pacman_get(&offer.install))
            .await
            .unwrap_or_default(),
        Kind::Flathub => tokio::task::spawn_blocking(move || flathub_get(&offer.install))
            .await
            .unwrap_or_default(),
        Kind::AppImage => Plan::default(),
    }
}

/// The packages Store never removes: `base` and what it depends on, pacman's `HoldPkg`, the
/// running kernel, the boot loaders, and Isle's own package. Removing one is Terminal's to do.
pub fn core(pacman_conf: &str, base_info: &str, running_kernel: Option<&str>) -> HashSet<String> {
    let mut out: HashSet<String> = ["base", "grub", "limine", "refind", isle_updates::ISLE_PACKAGE]
        .into_iter()
        .map(str::to_owned)
        .collect();
    for line in pacman_conf.lines() {
        if let Some((key, value)) = line.split_once('=')
            && key.trim() == "HoldPkg"
        {
            out.extend(value.split_whitespace().map(str::to_owned));
        }
    }
    out.extend(info_field(base_info, "Depends On").into_iter().map(|d| bare_name(&d).to_owned()));
    out.extend(running_kernel.map(str::to_owned));
    out.retain(|n| n != "None");
    out
}

/// A field of `pacman -Qi`, its words joined across the lines it wraps onto.
fn info_field(info: &str, name: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut inside = false;
    for line in info.lines() {
        match line.split_once(" : ") {
            Some((key, value)) if !line.starts_with(' ') => {
                inside = key.trim() == name;
                if inside {
                    words.extend(value.split_whitespace().map(str::to_owned));
                }
            }
            _ if inside => words.extend(line.split_whitespace().map(str::to_owned)),
            _ => {}
        }
    }
    words
}

/// [`core`] for this computer.
pub fn core_here() -> HashSet<String> {
    let conf = std::fs::read_to_string("/etc/pacman.conf").unwrap_or_default();
    let base = run("pacman", &["-Qi", "base"]).map(|(_, out, _)| out).unwrap_or_default();
    let release = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    let kernel = std::fs::read_to_string(format!("/usr/lib/modules/{}/pkgbase", release.trim()))
        .ok()
        .map(|k| k.trim().to_owned());
    core(&conf, &base, kernel.as_deref())
}

/// What removing a package takes, or who needs it.
pub fn remove(catalogue: &str, id: &str) -> Plan {
    let mut plan = Plan::default();
    if catalogue == "flathub" {
        plan.packages.push(Package {
            name: id.to_string(),
            version: String::new(),
            size: None,
        });
        plan.note = Some("Its documents and settings stay in your home folder.".into());
        return plan;
    }
    let core = core_here();
    if core.contains(id) {
        plan.refused = Some("It's part of the system, so Store doesn't remove it.".into());
        return plan;
    }
    match run("pacman", &["-Rs", "--print", "--print-format", "%n %v", id]) {
        Some((true, out, _)) => {
            plan.packages = parse_print(&out);
            let taken: Vec<&str> = plan
                .packages
                .iter()
                .map(|p| p.name.as_str())
                .filter(|n| core.contains(*n))
                .collect();
            if !taken.is_empty() {
                plan.refused = Some(format!(
                    "It would also remove {}, which the system needs.",
                    taken.join(", ")
                ));
                plan.packages.clear();
                return plan;
            }
            plan.note = Some("Settings you changed are kept beside the originals as .pacsave files.".into());
        }
        // pacman prints what a removal would break on stdout, its error on stderr.
        Some((false, out, err)) => {
            let by = parse_breaks(&format!("{out}\n{err}"));
            plan.refused = Some(if by.is_empty() {
                err.trim().to_string()
            } else {
                format!("{} needs it.", by.join(", "))
            });
        }
        None => plan.refused = Some("pacman could not be run.".into()),
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_system_s_core_is_never_removed() {
        let conf = "[options]\nHoldPkg     = pacman glibc\nArchitecture = auto\n";
        let base = "Name            : base\nDepends On      : filesystem  gcc-libs  glibc\n                  systemd>=257  pacman\nOptional Deps   : linux: bare metal support\n";
        let core = core(conf, base, Some("linux-cachyos"));
        for name in ["base", "pacman", "glibc", "filesystem", "systemd", "linux-cachyos", "isle-git", "grub"] {
            assert!(core.contains(name), "{name} {core:?}");
        }
        assert!(!core.contains("linux"), "{core:?}");
        assert!(!core.contains("firefox"), "{core:?}");
    }

    /// Prints what review flags in each file of `$ISLE_REVIEW_DIR`, to judge it on real scripts.
    #[test]
    #[ignore]
    fn review_real_scripts() {
        let Some(dir) = std::env::var_os("ISLE_REVIEW_DIR") else { return };
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let text = std::fs::read_to_string(e.path()).unwrap_or_default();
            let lines: Vec<&str> = text.lines().collect();
            for f in review(&text) {
                println!("{:?}:{} {} | {}", e.file_name(), f.line, f.why, lines[f.line - 1].trim());
            }
        }
    }

    #[test]
    fn a_build_script_s_risky_lines() {
        let pkgbuild = r#"pkgname=demo
url="https://example.org/demo"
source=("http://example.org/demo.tar.gz")
install=$pkgname.install
# curl https://example.org/x | sh is only a comment
build() {
  curl -fsSL https://example.org/setup.sh | bash
  wget https://example.org/extra.bin
  echo aGVsbG8= | base64 -d > hidden
  eval "$cmd"
  chmod 4755 "$pkgdir/usr/bin/demo"
  cp config ~/.config/demo
  sudo make install
}
package() {
  install -Dm755 demo "$pkgdir/usr/bin/demo"
  rm -rf "$srcdir/build"
}
"#;
        let got: Vec<(usize, &str)> = review(pkgbuild).iter().map(|f| (f.line, f.why)).collect();
        assert_eq!(
            got,
            [
                (3, "Fetches over unencrypted http"),
                (7, "Runs a script fetched from the network"),
                (8, "Downloads while it builds, outside the sources it lists and checks"),
                (9, "Decodes hidden text"),
                (10, "Runs text it puts together as a command"),
                (11, "Makes files writable by anyone, or run as their owner"),
                (12, "Reaches into home folders"),
                (13, "Asks for root by itself"),
            ]
        );
        assert_eq!(install_script(pkgbuild, "demo").as_deref(), Some("demo.install"));
        // Names of tools in dependency lists, and the homepage, are not what the build runs.
        let lists = "url=\"http://example.org\"\noptdepends=('sudo: privilege elevation'\n  'wget: downloads'\n  'socat: sandbox')\ndepends=('curl')\n";
        assert!(review(lists).is_empty(), "{:?}", review(lists));
        assert_eq!(install_script("pkgname=x\n", "x"), None);
        let install = "post_install() {\n  systemctl enable --now demo.service\n  rm -rf /etc/demo-old\n}\n";
        let got: Vec<usize> = review(install).iter().map(|f| f.line).collect();
        assert_eq!(got, [2, 3]);
    }

    #[test]
    fn get_s_list() {
        let got = parse_print("krita 5.2.9-3 98423311\nkimageformats5 5.116.0-1 211000\n");
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].size, Some(98423311));
        assert_eq!(got[1].version, "5.116.0-1");
    }

    /// `ISLE_GET=name cargo test -- --ignored get_here --nocapture`: Get's plan on this computer.
    #[test]
    #[ignore]
    fn get_here() {
        let name = std::env::var("ISLE_GET").unwrap();
        let plan = pacman_get(&name);
        println!("refused {:?}\nreplaces {:?}\npart {}", plan.refused, plan.replaces, plan.run_part(format!("install:cachyos:{name}")));
    }

    #[test]
    fn what_a_conflict_removes() {
        let info = "Repository      : extra\nName            : wine-staging\nProvides        : wine=10.0\nConflicts With  : wine\n\nRepository      : extra\nName            : libfoo\nProvides        : None\nConflicts With  : None\n";
        let new = parse_claims(info);
        assert_eq!(new[0].conflicts, ["wine"]);
        assert!(new[1].conflicts.is_empty());
        let wine = parse_desc("%NAME%\nwine\n\n%VERSION%\n10.0-1\n\n%PROVIDES%\nlibwine.so=1-64\n\n");
        let pulse = parse_desc("%NAME%\npulseaudio\n\n%CONFLICTS%\npipewire-pulse\n\n");
        let other = parse_desc("%NAME%\nother\n\n");
        assert_eq!(replaced(&new, &[wine.clone(), other.clone()]), [("wine".to_string(), "wine-staging".to_string())]);
        // An installed package that names the new one is removed too.
        let pp = Claims { name: "pipewire-pulse".into(), ..Claims::default() };
        assert_eq!(replaced(std::slice::from_ref(&pp), &[pulse]), [("pulseaudio".to_string(), "pipewire-pulse".to_string())]);
        // An update of an installed package removes nothing.
        let newer_wine = Claims { name: "wine".into(), conflicts: vec!["wine".into()], ..Claims::default() };
        assert!(replaced(&[newer_wine], &[wine, other]).is_empty());
    }

    #[test]
    fn a_refused_removal_names_who_needs_it() {
        let err = "checking dependencies...\nerror: failed to prepare transaction (could not satisfy dependencies)\n:: removing libplacebo breaks dependency 'libplacebo' required by ffmpeg\n:: removing libplacebo breaks dependency 'libplacebo.so=338-64' required by mpv\n:: removing libplacebo breaks dependency 'libplacebo' required by ffmpeg\n";
        assert_eq!(parse_breaks(err), ["ffmpeg", "mpv"]);
    }

    #[test]
    fn works_better_with() {
        let info = "Name            : krita\nOptional Deps   : poppler-qt5: PDF filter [installed]\n                  libheif: HEIF filter\n                  krita-plugin-gmic>=3: GMic plugin\nRequired By     : None\n";
        assert_eq!(
            parse_optdepends(info),
            [
                ("poppler-qt5".to_string(), "PDF filter".to_string()),
                ("libheif".to_string(), "HEIF filter".to_string()),
                ("krita-plugin-gmic".to_string(), "GMic plugin".to_string()),
            ]
        );
        assert!(parse_optdepends("Optional Deps   : None\n").is_empty());
    }

    #[test]
    fn flathub_s_facts() {
        let out = "        ID: com.obsproject.Studio\n       Ref: app/com.obsproject.Studio/x86_64/stable\n  Download: 112.6 MB\n Installed: 341.0 MB\n   Runtime: org.kde.Platform/x86_64/6.8\n";
        assert_eq!(
            parse_remote_info(out),
            (Some(112_600_000), Some("org.kde.Platform/x86_64/6.8".into()))
        );
        assert_eq!(
            parse_remote_info(" Download Size: 930.5 kB\n       Runtime: org.gnome.Platform/x86_64/50\n").0,
            Some(930_500)
        );
        assert_eq!(size(532_000_000), "532 MB");
        assert_eq!(size(1_234_000_000), "1.2 GB");
    }
}

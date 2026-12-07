//! The system's catalogue: every repository package, filled in from what describes it (B195).

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};

use crate::appstream::Component;
use crate::catalogue::{Kind, Offer};

/// A package the repositories have, from `pacman -Ss`.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub repo: String,
    pub name: String,
    pub version: String,
    pub summary: String,
}

/// `pacman -Ss` with no terms: each package once, from the first repository listing it.
pub fn parse_listed(out: &str) -> Vec<Listed> {
    let mut seen = HashSet::new();
    let mut found: Vec<Listed> = Vec::new();
    let mut keep = false;
    for line in out.lines() {
        if let Some(summary) = line.strip_prefix("    ") {
            if keep && let Some(last) = found.last_mut() {
                last.summary = summary.trim().to_string();
            }
            continue;
        }
        let mut words = line.split_whitespace();
        let (Some(at), Some(version)) = (words.next(), words.next()) else {
            keep = false;
            continue;
        };
        let Some((repo, name)) = at.split_once('/') else {
            keep = false;
            continue;
        };
        keep = seen.insert(name.to_string());
        if keep {
            found.push(Listed {
                repo: repo.to_string(),
                name: name.to_string(),
                version: version.to_string(),
                summary: String::new(),
            });
        }
    }
    found
}

/// Every package the repositories have on this computer.
pub fn listed_here() -> Vec<Listed> {
    std::process::Command::new("pacman")
        .arg("-Ss")
        .env("LC_ALL", "C")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| parse_listed(&String::from_utf8_lossy(&o.stdout)))
        .unwrap_or_default()
}

/// The desktop entries each package installs, by package name, from a pacman `.files`
/// database (a tar of `<name>-<version>-<rel>/files`), decompressed.
pub fn desktop_entries(tar: impl Read) -> HashMap<String, Vec<String>> {
    let mut out = HashMap::new();
    let mut archive = tar::Archive::new(tar);
    let Ok(entries) = archive.entries() else {
        return out;
    };
    for mut entry in entries.flatten() {
        let Ok(path) = entry.path().map(|p| p.into_owned()) else {
            continue;
        };
        if path.file_name().is_none_or(|f| f != "files") {
            continue;
        }
        let Some(dir) = path.parent().and_then(Path::to_str).map(str::to_owned) else {
            continue;
        };
        let mut text = String::new();
        if entry.read_to_string(&mut text).is_err() {
            continue;
        }
        let ids: Vec<String> = text
            .lines()
            .filter_map(|l| l.strip_prefix("usr/share/applications/"))
            .filter(|f| !f.contains('/'))
            .filter_map(|f| f.strip_suffix(".desktop"))
            .map(str::to_owned)
            .collect();
        if ids.is_empty() {
            continue;
        }
        // `name-version-rel`: the name is what is left after the last two hyphens.
        let mut parts = dir.rsplitn(3, '-');
        let (_, _, name) = (parts.next(), parts.next(), parts.next());
        if let Some(name) = name {
            out.insert(name.to_string(), ids);
        }
    }
    out
}

/// [`desktop_entries`] of a `.files` database on disk, zstd- or gzip-compressed.
pub fn desktop_entries_file(path: &Path) -> HashMap<String, Vec<String>> {
    let Ok(mut file) = std::fs::File::open(path) else {
        return HashMap::new();
    };
    let mut magic = [0u8; 4];
    if file.read_exact(&mut magic).is_err() {
        return HashMap::new();
    }
    drop(file);
    if magic[..2] == [0x1f, 0x8b] {
        return std::fs::File::open(path)
            .map(|f| desktop_entries(flate2::read::GzDecoder::new(f)))
            .unwrap_or_default();
    }
    let Ok(mut child) = std::process::Command::new("zstd")
        .args(["-dcq", "--"])
        .arg(path)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
    else {
        return HashMap::new();
    };
    let found = child.stdout.take().map(desktop_entries).unwrap_or_default();
    let _ = child.wait();
    found
}

/// The mirrors of `repo` in `pacman.conf`, in pacman's order, read from its `Server` lines and
/// the files its `Include` lines name, with `$repo` and `$arch` filled in.
pub fn mirrors(
    pacman_conf: &str,
    repo: &str,
    read: impl Fn(&str) -> Option<String>,
) -> Vec<String> {
    let mut inside = false;
    let mut arch = std::env::consts::ARCH.to_string();
    let mut out = Vec::new();
    let server = |line: &str| -> Option<String> {
        let (k, v) = line.split_once('=')?;
        (k.trim() == "Server").then(|| v.trim().to_string())
    };
    for line in pacman_conf.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == format!("[{repo}]");
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        if key == "Architecture" && value != "auto" {
            arch = value.split_whitespace().next().unwrap_or(value).to_string();
        }
        if !inside {
            continue;
        }
        match key {
            "Server" => out.push(value.to_string()),
            "Include" => out.extend(read(value).into_iter().flat_map(|l| {
                l.lines()
                    .filter_map(|l| server(l.trim()))
                    .collect::<Vec<_>>()
            })),
            _ => {}
        }
    }
    out.into_iter()
        .map(|s| s.replace("$repo", repo).replace("$arch", &arch))
        .collect()
}

/// Isle's own word on apps only CachyOS's repositories have, which nothing else describes: the
/// package, its name, and the AppStream category Browse files it under.
pub const KNOWN: &[(&str, &str, &str)] = &[
    ("heroic-games-launcher", "Heroic Games Launcher", "Game"),
    ("heroic-games-launcher-bin", "Heroic Games Launcher", "Game"),
    ("faugus-launcher", "Faugus Launcher", "Game"),
    ("rare", "Rare", "Game"),
    ("ryujinx", "Ryujinx", "Game"),
    ("protonplus", "ProtonPlus", "Game"),
    ("protonup-qt", "ProtonUp-Qt", "Game"),
    ("epic-games-launcher-bin", "Epic Games Launcher", "Game"),
    ("unciv-bin", "Unciv", "Game"),
    ("extremetuxracer", "Extreme Tux Racer", "Game"),
    ("mangojuice", "MangoJuice", "Game"),
    ("sunshine", "Sunshine", "Game"),
    ("parsec-bin", "Parsec", "Network"),
    ("brave-bin", "Brave", "Network"),
    ("zen-browser-bin", "Zen Browser", "Network"),
    ("helium-browser-bin", "Helium", "Network"),
    ("floorp-bin", "Floorp", "Network"),
    ("waterfox-bin", "Waterfox", "Network"),
    ("mullvad-browser-bin", "Mullvad Browser", "Network"),
    ("ungoogled-chromium-bin", "Ungoogled Chromium", "Network"),
    ("cromite-bin", "Cromite", "Network"),
    ("firefox-esr-bin", "Firefox ESR", "Network"),
    ("cachy-browser", "Cachy Browser", "Network"),
    ("vesktop-bin", "Vesktop", "Network"),
    ("equibop", "Equibop", "Network"),
    ("webcord", "WebCord", "Network"),
    ("discord-screenaudio", "Discord Screenaudio", "Network"),
    ("teams-for-linux", "Teams for Linux", "Network"),
    ("ayugram-desktop", "AyuGram", "Network"),
    ("kotatogram-desktop-bin", "Kotatogram", "Network"),
    ("localsend", "LocalSend", "Network"),
    ("r-quick-share", "Quick Share", "Network"),
    ("freetube", "FreeTube", "AudioVideo"),
    ("jdownloader2", "JDownloader", "Network"),
    ("qbittorrent-qt5", "qBittorrent", "Network"),
    ("mailspring", "Mailspring", "Network"),
    ("betterbird-bin", "Betterbird", "Network"),
    ("proton-mail-bin", "Proton Mail", "Network"),
    ("proton-pass", "Proton Pass", "Utility"),
    ("cryptomator", "Cryptomator", "Utility"),
    ("joplin-desktop", "Joplin", "Office"),
    ("onlyoffice-bin", "ONLYOFFICE", "Office"),
    ("ms-office-electron-bin", "MS Office Electron", "Office"),
    ("vscodium", "VSCodium", "Development"),
    ("cursor-bin", "Cursor", "Development"),
    ("github-desktop", "GitHub Desktop", "Development"),
    ("mongodb-compass", "MongoDB Compass", "Development"),
    ("theia-bin", "Theia", "Development"),
    ("davinci-resolve", "DaVinci Resolve", "AudioVideo"),
    ("clementine", "Clementine", "AudioVideo"),
    ("noisetorch", "NoiseTorch", "AudioVideo"),
    ("pwvucontrol", "pwvucontrol", "AudioVideo"),
    (
        "obs-studio-browser",
        "OBS Studio (with browser)",
        "AudioVideo",
    ),
    ("qview", "qView", "Graphics"),
    ("czkawka-gui", "Czkawka", "Utility"),
    ("krokiet", "Krokiet", "Utility"),
    ("freefilesync", "FreeFileSync", "Utility"),
    ("stacer", "Stacer", "System"),
    (
        "system-monitoring-center",
        "System Monitoring Center",
        "System",
    ),
    ("ventoy-bin", "Ventoy", "System"),
    ("etcher-bin", "balenaEtcher", "System"),
    ("opentabletdriver", "OpenTabletDriver", "System"),
];

/// An app that a matching Flathub component describes, for an app only CachyOS's repositories
/// have: by its desktop entry's id, which is the component's.
fn described<'a>(ids: &[String], flathub: &'a HashMap<String, Component>) -> Option<&'a Component> {
    ids.iter().find_map(|id| flathub.get(&id.to_lowercase()))
}

/// The system's catalogue. `appstream` is what Arch's AppStream describes; `listed` every package
/// the repositories have; `desktops` the desktop entries of packages AppStream doesn't describe;
/// `flathub` Flathub's components with the folder or address their icons are under.
pub fn catalogue(
    appstream: Vec<Offer>,
    listed: &[Listed],
    desktops: &HashMap<String, Vec<String>>,
    flathub: &[(Component, Icons)],
) -> Vec<Offer> {
    let described_here: HashSet<String> = appstream.iter().map(|o| o.install.clone()).collect();
    let by_id: HashMap<String, Component> = flathub
        .iter()
        .map(|(c, _)| (c.id.trim_end_matches(".desktop").to_lowercase(), c.clone()))
        .collect();
    let icons_of: HashMap<String, &Icons> = flathub
        .iter()
        .map(|(c, i)| (c.id.trim_end_matches(".desktop").to_lowercase(), i))
        .collect();
    // An app is one package's: AppStream's, else the first to claim its desktop entry or name,
    // a plain name before its `-bin` and `-git` variants.
    let key = |id: &str| id.trim_end_matches(".desktop").to_lowercase();
    let mut claimed: HashSet<String> = appstream.iter().map(|o| key(&o.id)).collect();
    claimed.extend(appstream.iter().map(|o| o.name.to_lowercase()));
    let variant = |n: &str| {
        ["-git", "-bin", "-nightly-bin", "-devel"]
            .iter()
            .any(|v| n.ends_with(v))
    };
    let mut order: Vec<&Listed> = listed
        .iter()
        .filter(|l| !described_here.contains(&l.name))
        .collect();
    order.sort_by_key(|l| variant(&l.name));
    let mut out = appstream;
    for l in order {
        let mut o = Offer {
            kind: Kind::Cachyos,
            id: l.name.clone(),
            install: l.name.clone(),
            name: l.name.clone(),
            summary: l.summary.clone(),
            description: Vec::new(),
            icon: None,
            categories: Vec::new(),
            screenshots: Vec::new(),
            licence: None,
            homepage: None,
            developer: None,
            version: Some(l.version.clone()),
            aur: None,
            app: false,
            verified: false,
        };
        let known = KNOWN.iter().find(|(p, ..)| *p == l.name);
        let ids = desktops.get(&l.name);
        let mut claims: Vec<String> = ids.into_iter().flatten().map(|i| key(i)).collect();
        claims.extend(known.map(|(_, name, _)| name.to_lowercase()));
        if claims.is_empty() || claims.iter().any(|c| claimed.contains(c)) {
            out.push(o);
            continue;
        }
        if let Some(c) = ids.and_then(|ids| described(ids, &by_id)) {
            claims.push(c.name.to_lowercase());
        }
        if claims.iter().any(|c| claimed.contains(c)) {
            out.push(o);
            continue;
        }
        claimed.extend(claims);
        o.app = true;
        if let Some(ids) = ids {
            o.id = ids[0].clone();
            if let Some(c) = described(ids, &by_id) {
                let key = c.id.trim_end_matches(".desktop").to_lowercase();
                o.icon = icons_of.get(&key).and_then(|i| i.of(c));
                o.name = c.name.clone();
                if !c.summary.is_empty() {
                    o.summary = c.summary.clone();
                }
                o.description = c.description.clone();
                o.categories = c.categories.clone();
                o.screenshots = c.screenshots.clone();
                o.licence = c.licence.clone();
                o.homepage = c.homepage.clone();
                o.developer = c.developer.clone();
            }
        }
        if let Some((_, name, category)) = known {
            if o.name == l.name {
                o.name = name.to_string();
            }
            if o.categories.is_empty() {
                o.categories = vec![category.to_string()];
            }
        }
        out.push(o);
    }
    out
}

/// Where a Flathub component's icons are: a folder of cached icons, or the addresses in it.
#[derive(Clone, Debug)]
pub enum Icons {
    Folder(PathBuf),
    Remote,
}

impl Icons {
    fn of(&self, c: &Component) -> Option<PathBuf> {
        match self {
            Icons::Folder(dir) => c.icon_path(dir, 128),
            Icons::Remote => c.remote_icon.clone().map(PathBuf::from),
        }
    }
}

/// Flathub's components for describing apps: flatpak's copy where Flathub is set up, with its
/// cached icons, else `downloaded`, Flathub's own catalogue, with the icons' addresses.
pub fn flathub_components(home: &Path, root: &Path, downloaded: &Path) -> Vec<(Component, Icons)> {
    let apps = |all: Vec<Component>, icons: Icons| -> Vec<(Component, Icons)> {
        all.into_iter()
            .filter(Component::is_app)
            .map(|c| (c, icons.clone()))
            .collect()
    };
    for dir in crate::catalogue::flathub_places(home, root) {
        if let Ok(all) = crate::appstream::read_file(&dir.join("appstream.xml.gz")) {
            return apps(all, Icons::Folder(dir.join("icons")));
        }
    }
    crate::appstream::read_file(downloaded)
        .map(|all| apps(all, Icons::Remote))
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SS: &str = "cachyos-znver4/bash 5.3.20-2 [installed]
    The GNU Bourne Again shell
cachyos/heroic-games-launcher 2.22.4-2 (games)
    An Open Source Launcher for GOG, Epic Games and Amazon Games
core/bash 5.3.20-1 [installed]
    The GNU Bourne Again shell
extra/sunshine 1.0-1
    Self-hosted game stream host
extra/krita 5.2-1
    Edit and paint images
cachyos/heroic-games-launcher-bin 2.22.1-2
    Heroic, prebuilt
cachyos/krita-git 6.0-1
    Krita from git
";

    #[test]
    fn each_package_once_from_its_first_repository() {
        let l = parse_listed(SS);
        assert_eq!(l.len(), 6);
        assert_eq!(
            (l[0].repo.as_str(), l[0].name.as_str()),
            ("cachyos-znver4", "bash")
        );
        assert_eq!(l[0].summary, "The GNU Bourne Again shell");
        assert_eq!(l[1].name, "heroic-games-launcher");
        assert_eq!(l[1].version, "2.22.4-2");
    }

    #[test]
    fn a_files_database_s_desktop_entries() {
        let mut b = tar::Builder::new(Vec::new());
        for (dir, files) in [
            (
                "heroic-games-launcher-2.22.4-2",
                "%FILES%\nopt/Heroic/heroic\nusr/share/applications/heroic.desktop\n",
            ),
            ("libfoo-1.0-1", "%FILES%\nusr/lib/libfoo.so\n"),
            (
                "odd-name-x-1.0-1",
                "%FILES%\nusr/share/applications/sub/no.desktop\nusr/share/applications/odd.desktop\n",
            ),
        ] {
            let mut h = tar::Header::new_gnu();
            h.set_size(files.len() as u64);
            h.set_mode(0o644);
            h.set_cksum();
            b.append_data(&mut h, format!("{dir}/files"), files.as_bytes())
                .unwrap();
        }
        let got = desktop_entries(&b.into_inner().unwrap()[..]);
        assert_eq!(got.len(), 2);
        assert_eq!(got["heroic-games-launcher"], ["heroic"]);
        assert_eq!(got["odd-name-x"], ["odd"]);
    }

    #[test]
    fn a_repository_s_mirrors_in_order() {
        let conf = "[options]\nArchitecture = auto\n[core]\nInclude = /etc/pacman.d/mirrorlist\n[cachyos]\nInclude = /etc/pacman.d/cachyos-mirrorlist\n";
        let list = "## Worldwide\n#Server = https://old/$repo\nServer = https://mirror.example/cachyos/repo/$arch/$repo\n";
        let list = format!("{list}Server = https://second.example/$repo\n");
        let got = mirrors(conf, "cachyos", |p| {
            (p == "/etc/pacman.d/cachyos-mirrorlist").then(|| list.clone())
        });
        assert_eq!(
            got,
            [
                format!(
                    "https://mirror.example/cachyos/repo/{}/cachyos",
                    std::env::consts::ARCH
                ),
                "https://second.example/cachyos".to_string()
            ]
        );
        assert!(mirrors("[extra]\nServer = https://x/$repo\n", "cachyos", |_| None).is_empty());
    }

    #[test]
    fn packages_nothing_describes_are_filled_in_where_something_does() {
        let krita = Offer {
            kind: Kind::Cachyos,
            id: "org.kde.krita.desktop".into(),
            install: "krita".into(),
            name: "Krita".into(),
            summary: String::new(),
            description: Vec::new(),
            icon: None,
            categories: vec!["Graphics".into()],
            screenshots: Vec::new(),
            licence: None,
            homepage: None,
            developer: None,
            version: None,
            aur: None,
            app: true,
            verified: false,
        };
        let desktops = HashMap::from([
            (
                "heroic-games-launcher".to_string(),
                vec!["heroic".to_string()],
            ),
            (
                "heroic-games-launcher-bin".to_string(),
                vec!["heroic".to_string()],
            ),
            ("krita-git".to_string(), vec!["org.kde.krita".to_string()]),
            (
                "sunshine".to_string(),
                vec!["dev.lizardbyte.app.Sunshine".to_string()],
            ),
        ]);
        let sunshine = Component {
            id: "dev.lizardbyte.app.Sunshine".into(),
            name: "Sunshine".into(),
            summary: "Game streaming host".into(),
            categories: vec!["Game".into()],
            remote_icon: Some("https://dl.flathub.org/x.png".into()),
            ..Component::default()
        };
        let all = catalogue(
            vec![krita],
            &parse_listed(SS),
            &desktops,
            &[(sunshine, Icons::Remote)],
        );
        let get = |n: &str| all.iter().find(|o| o.install == n).unwrap();
        assert_eq!(all.iter().filter(|o| o.install == "krita").count(), 1);
        // A variant of an app already listed is a package.
        assert!(!get("heroic-games-launcher-bin").app);
        assert!(!get("krita-git").app);
        let bash = get("bash");
        assert!(!bash.app);
        assert_eq!(bash.summary, "The GNU Bourne Again shell");
        let heroic = get("heroic-games-launcher");
        assert!(heroic.app);
        assert_eq!(heroic.name, "Heroic Games Launcher");
        assert_eq!(heroic.categories, ["Game"]);
        let sun = get("sunshine");
        assert_eq!(
            (sun.name.as_str(), sun.summary.as_str()),
            ("Sunshine", "Game streaming host")
        );
        assert_eq!(
            sun.icon.as_deref(),
            Some(Path::new("https://dl.flathub.org/x.png"))
        );
        assert_eq!(sun.categories, ["Game"]);
    }
}

//! Store's worker: follows `Updates1`, reads the installed apps and the catalogues, works out
//! what Get and Remove do, and carries the window's asks to the compositor.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use isle_catalog::catalogue::{self, Kind, Offer};
use isle_catalog::system;

use futures_channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use futures_util::StreamExt;
use tracing::warn;

use crate::installed::{self, App};
use crate::plan::{self, Plan};
use crate::services::{self, Service};

pub enum Event {
    /// `Updates1.Status`, read again on every change.
    Status(serde_json::Value),
    Installed(Vec<App>),
    /// Every package installed, by name.
    Packages(HashSet<String>),
    /// The packages no repository has, as `pacman -Qm` gives them: name and version.
    Foreign(Vec<(String, String)>),
    /// The packages installed on purpose, not as another's dependency (`pacman -Qe`).
    Explicit(Vec<(String, String)>),
    /// The packages Store never removes.
    Core(HashSet<String>),
    /// Names no installed package has but one provides, with the package providing each.
    Provided(HashMap<String, String>),
    /// The services an installed package ships, by package.
    Services(String, Vec<Service>),
    /// CachyOS's and Flathub's apps.
    Offers(Vec<Offer>),
    /// Catalogue icons made drawable: the catalogue's file and the drawable one.
    Icons(Vec<(PathBuf, Option<PathBuf>)>),
    /// A screenshot fetched: its address and the local copy, or none when it could not be.
    Shot(String, Option<PathBuf>),
    /// The AUR's answer to a search.
    Aur(String, Result<Vec<Offer>, String>),
    /// What Get or Remove would do, by the key it was asked under.
    Plan(String, Plan),
    /// The registered AppImages and whether each can update, by entry id.
    Images(std::collections::HashMap<String, Image>),
    /// Why the last ask was refused or failed.
    Failed(String),
    /// An opened file as Store now knows it, by the path it was opened as.
    File(PathBuf, crate::file::FileRead),
}

#[derive(Debug)]
pub enum Ask {
    /// A run of a part: `system`, `flathub`, `flathub:<id>`, an AUR part with its pins.
    Install(String),
    Check,
    Stop,
    Launch(String),
    /// The restart a system update owes, through the session's confirmation.
    Restart,
    /// An AppImage to the Trash, by its entry id.
    Trash(String),
    /// A file Store was opened with, read as an AppImage.
    ReadFile(PathBuf),
    /// An opened file's Get or Update, by the path it was opened as.
    InstallFile(PathBuf, Box<crate::file::FileApp>),
    Rescan,
    Icons(Vec<PathBuf>),
    Shots(Vec<String>),
    SearchAur(String),
    PlanGet(String, Offer),
    /// The review of AUR packages to update, by key, with the versions installed.
    PlanUpdate(String, Vec<String>, std::collections::HashMap<String, String>),
    PlanRemove(String, String, String),
    /// The services a package ships.
    Services(String),
    /// Enables and starts a package's service: the package, the unit, and whether it is a
    /// user unit.
    StartService(String, String, bool),
}

#[derive(Clone)]
pub struct Data(UnboundedSender<Ask>);

impl PartialEq for Data {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Data {
    pub fn ask(&self, ask: Ask) {
        let _ = self.0.unbounded_send(ask);
    }

    /// A Data no worker reads, its asks kept for a test to look at.
    #[cfg(test)]
    pub fn detached() -> (Data, UnboundedReceiver<Ask>) {
        let (asks, asked) = unbounded();
        (Data(asks), asked)
    }
}

pub fn start(
    worker: &isle_app::Worker,
    bus: Option<zbus::Connection>,
) -> (Data, UnboundedReceiver<Event>) {
    let (asks, asked) = unbounded();
    let (events, rx) = unbounded();
    worker.spawn(run(asked, events, bus));
    (Data(asks), rx)
}

/// An AppImage and how it updates.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub path: PathBuf,
    /// Its embedded update information, if it has any.
    pub info: Option<String>,
    /// From `appimageupdatetool -j`: `None` when the tool is not installed or could not tell.
    pub newer: Option<bool>,
}

/// Moves the image registered as `id` to its trash; why not, when it could not.
fn trash_image(id: &str) -> Option<String> {
    let home = isle_apps::appimage::data_home()?;
    let image = isle_apps::appimage::registered(&home.join("applications"))
        .into_values()
        .find(|r| r.id == id)?
        .image;
    isle_fs::trash::trash(&image).err().map(|e| format!("Couldn't move it to the Trash: {e}"))
}

fn images() -> std::collections::HashMap<String, Image> {
    let Some(home) = isle_apps::appimage::data_home() else {
        return Default::default();
    };
    let tool = isle_updates::appimage_tool();
    isle_apps::appimage::registered(&home.join("applications"))
        .into_values()
        .map(|r| {
            let info = isle_apps::appimage::update_info(&r.image);
            // `-j` exits 1 when an update is available and 0 when the image is current.
            let newer = tool
                .as_ref()
                .filter(|_| info.is_some())
                .map(|tool| {
                    std::process::Command::new(tool)
                        .arg("-j")
                        .arg(&r.image)
                        .output()
                        .ok()
                        .and_then(|o| match o.status.code() {
                            Some(0) => Some(false),
                            Some(1) => Some(true),
                            _ => None,
                        })
                })
                .flatten();
            (
                r.id,
                Image {
                    path: r.image,
                    info,
                    newer,
                },
            )
        })
        .collect()
}

fn packages() -> HashSet<String> {
    std::fs::read_dir("/var/lib/pacman/local")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|d| {
            let dir = d.file_name().to_string_lossy().into_owned();
            let mut parts = dir.rsplitn(3, '-');
            parts.next()?;
            parts.next()?;
            parts.next().map(str::to_owned)
        })
        .collect()
}

/// Names no installed package has but one provides: `vim` when `gvim` is installed.
fn provided() -> HashMap<String, String> {
    let all = plan::installed_claims(Path::new("/"));
    let names: HashSet<&str> = all.iter().map(|c| c.name.as_str()).collect();
    let mut out = HashMap::new();
    for c in &all {
        for p in &c.provides {
            let n = plan::bare_name(p);
            if !names.contains(n) {
                out.entry(n.to_string()).or_insert_with(|| c.name.clone());
            }
        }
    }
    out
}

fn foreign() -> Vec<(String, String)> {
    listed("-Qm")
}

fn explicit() -> Vec<(String, String)> {
    listed("-Qe")
}

/// `pacman`'s `name version` lines for a query.
fn listed(query: &str) -> Vec<(String, String)> {
    std::process::Command::new("pacman")
        .arg(query)
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .filter_map(|l| l.split_once(' '))
                .map(|(n, v)| (n.to_owned(), v.to_owned()))
                .collect()
        })
        .unwrap_or_default()
}

fn cache(kind: &str) -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("isle/store").join(kind)
}

fn offers() -> Vec<Offer> {
    let root = Path::new("/");
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let desktops = system::desktop_entries_file(&cache("files").join(FILES));
    let flathub = system::flathub_components(&home, root, &cache("flathub").join("appstream.xml.gz"));
    let own = system::installed_metainfo(root);
    let mut all = system::catalogue(catalogue::repositories(root), &system::listed_here(), &desktops, &flathub, &own);
    // An app built from the AUR is described by its own metainfo, as the AUR describes none.
    all.extend(
        foreign()
            .iter()
            .filter_map(|(n, v)| own.get(n).map(|c| system::installed_offer(Kind::Aur, n, v, c))),
    );
    all.extend(catalogue::flathub(&home, root));
    all
}

/// pacman's keyring, from `GPGDir` in its configuration.
fn keyring(conf: &str) -> PathBuf {
    let dir = conf
        .lines()
        .filter_map(|l| l.trim().strip_prefix("GPGDir"))
        .filter_map(|r| r.trim_start().strip_prefix('='))
        .map(|d| d.trim().to_string())
        .next()
        .unwrap_or_else(|| "/etc/pacman.d/gnupg/".into());
    Path::new(&dir).join("pubring.kbx")
}

/// Whether `sig` is a good signature of `file` by a key in pacman's keyring.
fn signed(file: &Path, sig: &Path, conf: &str) -> bool {
    std::process::Command::new("gpgv")
        .arg("--keyring")
        .arg(keyring(conf))
        .arg(sig)
        .arg(file)
        .output()
        .is_ok_and(|o| o.status.success())
}

/// The repository whose packages Arch's AppStream doesn't describe, and its file database.
const REPO: &str = "cachyos";
const FILES: &str = "cachyos.files";

fn modified(path: &std::path::Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

async fn download(url: &str, to: &std::path::Path) -> bool {
    let got = async {
        let bytes = reqwest::Client::new()
            .get(url)
            .timeout(std::time::Duration::from_secs(120))
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?
            .bytes()
            .await
            .ok()?;
        std::fs::create_dir_all(to.parent()?).ok()?;
        let part = to.with_extension("part");
        std::fs::write(&part, &bytes).ok()?;
        std::fs::rename(&part, to).ok()
    };
    got.await.is_some()
}

/// Fetches what describes the system's packages when it is out of date: CachyOS's file database
/// after pacman synced its own (B195), and Flathub's catalogue weekly where flatpak keeps none.
/// Whether anything new came.
async fn refresh_descriptions() -> bool {
    let root = std::path::Path::new("/");
    let mut fetched = false;
    let files = cache("files").join(FILES);
    let synced = modified(&root.join(format!("var/lib/pacman/sync/{REPO}.db")));
    if synced.is_some() && modified(&files) < synced {
        let conf = std::fs::read_to_string("/etc/pacman.conf").unwrap_or_default();
        let (new, sig) = (files.with_file_name(format!("{FILES}.new")), files.with_file_name(format!("{FILES}.sig")));
        // The next mirror when one fails, refuses or serves a file the repository didn't sign.
        for server in system::mirrors(&conf, REPO, |p| std::fs::read_to_string(p).ok()).iter().take(5) {
            if download(&format!("{server}/{FILES}"), &new).await
                && download(&format!("{server}/{FILES}.sig"), &sig).await
                && signed(&new, &sig, &conf)
                && std::fs::rename(&new, &files).is_ok()
            {
                fetched = true;
                break;
            }
        }
        let _ = std::fs::remove_file(&new);
    }
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let local = catalogue::flathub_places(&home, root)
        .iter()
        .any(|d| d.join("appstream.xml.gz").is_file());
    let flathub = cache("flathub").join("appstream.xml.gz");
    let week = std::time::Duration::from_secs(7 * 86_400);
    let stale = modified(&flathub).is_none_or(|m| m.elapsed().is_ok_and(|age| age > week));
    if !local && stale {
        fetched |= download("https://dl.flathub.org/repo/appstream/x86_64/appstream.xml.gz", &flathub).await;
    }
    fetched
}

async fn shot(url: String) -> Option<PathBuf> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    url.hash(&mut h);
    let ext = url.rsplit('.').next().filter(|e| e.len() <= 4).unwrap_or("png");
    let dir = cache("shots");
    let path = dir.join(format!("{:016x}.{ext}", h.finish()));
    if path.exists() {
        return Some(path);
    }
    let bytes = reqwest::Client::new()
        .get(&url)
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .bytes()
        .await
        .ok()?;
    std::fs::create_dir_all(&dir).ok()?;
    let part = path.with_extension("part");
    std::fs::write(&part, &bytes).ok()?;
    std::fs::rename(&part, &path).ok()?;
    Some(path)
}

/// The latest search asked for, so an older one's answer is dropped and typing is not a
/// request per key.
static LATEST: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());

async fn search_aur(term: String, events: UnboundedSender<Event>) {
    *LATEST.lock().unwrap() = term.clone();
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    if *LATEST.lock().unwrap() != term {
        return;
    }
    let got = catalogue::search_aur(&term).await;
    let _ = events.unbounded_send(Event::Aur(term, got));
}

/// The asks that only read, each in its own task so a slow one holds up none.
fn side(ask: Ask, events: &UnboundedSender<Event>) -> Option<Ask> {
    let events = events.clone();
    match ask {
        Ask::Icons(list) => {
            let (remote, list): (Vec<PathBuf>, Vec<PathBuf>) =
                list.into_iter().partition(|p| p.to_string_lossy().starts_with("https://"));
            for icon in remote {
                let events = events.clone();
                tokio::spawn(async move {
                    let got = shot(icon.to_string_lossy().into_owned()).await;
                    let _ = events.unbounded_send(Event::Icons(vec![(icon, got)]));
                });
            }
            tokio::task::spawn_blocking(move || {
                let dir = cache("icons");
                let made = list
                    .into_iter()
                    .map(|icon| {
                        let drawable = isle_catalog::icons::drawable(&icon, &dir);
                        (icon, drawable)
                    })
                    .collect();
                let _ = events.unbounded_send(Event::Icons(made));
            });
        }
        Ask::Shots(urls) => {
            for url in urls {
                let events = events.clone();
                tokio::spawn(async move {
                    let path = shot(url.clone()).await;
                    let _ = events.unbounded_send(Event::Shot(url, path));
                });
            }
        }
        Ask::SearchAur(term) => {
            tokio::spawn(search_aur(term, events));
        }
        Ask::PlanGet(key, offer) => {
            tokio::spawn(async move {
                let got = plan::get(offer).await;
                let _ = events.unbounded_send(Event::Plan(key, got));
            });
        }
        Ask::PlanUpdate(key, names, installed) => {
            tokio::spawn(async move {
                let got = plan::aur(names, installed).await;
                let _ = events.unbounded_send(Event::Plan(key, got));
            });
        }
        Ask::PlanRemove(key, catalogue, id) => {
            tokio::task::spawn_blocking(move || {
                let _ = events.unbounded_send(Event::Plan(key, plan::remove(&catalogue, &id)));
            });
        }
        Ask::Services(package) => {
            tokio::task::spawn_blocking(move || {
                let found = services::here(&package);
                let _ = events.unbounded_send(Event::Services(package, found));
            });
        }
        Ask::StartService(package, unit, user) => {
            tokio::task::spawn_blocking(move || {
                if let Err(why) = services::start(&unit, user) {
                    let _ = events.unbounded_send(Event::Failed(why));
                }
                let found = services::here(&package);
                let _ = events.unbounded_send(Event::Services(package, found));
            });
        }
        other => return Some(other),
    }
    None
}

fn scan() -> Vec<App> {
    let index = isle_apps::Index::scan(&isle_apps::Index::data_dirs());
    let mut icons = isle_apps::icons::Icons::papirus(true);
    let owners = installed::owners(std::path::Path::new("/"));
    let foreign: HashSet<String> = std::process::Command::new("pacman")
        .args(["-Qmq"])
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .lines()
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    installed::classify(index.entries(), &owners, &foreign, &mut |name| {
        icons.lookup(name, 64)
    })
}

async fn follow(bus: zbus::Connection, events: UnboundedSender<Event>) -> zbus::Result<()> {
    let proxy = isle_ipc::updates::UpdatesProxy::new(&bus).await?;
    let mut changed = proxy.receive_changed().await?;
    loop {
        let status = serde_json::from_str(&proxy.status().await?).unwrap_or_default();
        if events.unbounded_send(Event::Status(status)).is_err() {
            return Ok(());
        }
        if changed.next().await.is_none() {
            return Ok(());
        }
    }
}

async fn act(bus: &zbus::Connection, ask: Ask) -> Result<(), String> {
    let err = |e: zbus::Error| e.to_string();
    let updates = isle_ipc::updates::UpdatesProxy::new(bus)
        .await
        .map_err(err)?;
    let why = match ask {
        Ask::Install(part) => updates.install(&part).await.map_err(err)?,
        Ask::Check => updates.check().await.map(|()| String::new()).map_err(err)?,
        Ask::Stop => updates.stop().await.map_err(err)?,
        Ask::Launch(id) => {
            let windows = isle_ipc::windows::WindowsProxy::new(bus)
                .await
                .map_err(err)?;
            windows.launch(&id, "", &[]).await.map_err(err)?;
            String::new()
        }
        Ask::Restart => updates.restart().await.map(|()| String::new()).map_err(err)?,
        _ => String::new(),
    };
    if why.is_empty() { Ok(()) } else { Err(why) }
}

async fn run(
    mut asked: UnboundedReceiver<Ask>,
    events: UnboundedSender<Event>,
    bus: Option<zbus::Connection>,
) {
    let installed = tokio::task::spawn_blocking(scan).await.unwrap_or_default();
    let _ = events.unbounded_send(Event::Installed(installed));
    let _ = events.unbounded_send(Event::Packages(packages()));
    let _ = events.unbounded_send(Event::Foreign(foreign()));
    let _ = events.unbounded_send(Event::Explicit(explicit()));
    let _ = events.unbounded_send(Event::Core(plan::core_here()));
    let _ = events.unbounded_send(Event::Provided(provided()));
    {
        let events = events.clone();
        tokio::task::spawn_blocking(move || {
            let _ = events.unbounded_send(Event::Images(images()));
        });
    }
    {
        let events = events.clone();
        tokio::spawn(async move {
            let first = events.clone();
            let _ = tokio::task::spawn_blocking(move || {
                let _ = first.unbounded_send(Event::Offers(offers()));
            })
            .await;
            if refresh_descriptions().await {
                tokio::task::spawn_blocking(move || {
                    let _ = events.unbounded_send(Event::Offers(offers()));
                });
            }
        });
    }
    let Some(bus) = bus else {
        let _ = events.unbounded_send(Event::Failed("Isle is not running on this session.".into()));
        return;
    };
    {
        let (bus, events) = (bus.clone(), events.clone());
        tokio::spawn(async move {
            if let Err(e) = follow(bus, events).await {
                warn!("updates are not followed: {e}");
            }
        });
    }
    while let Some(ask) = asked.next().await {
        let ask = match ask {
            Ask::ReadFile(path) => {
                let events = events.clone();
                tokio::spawn(async move {
                    let at = path.clone();
                    let read = tokio::task::spawn_blocking(move || crate::file::read(&at))
                        .await
                        .unwrap_or(crate::file::FileRead::Unreadable);
                    let _ = events.unbounded_send(Event::File(path, read));
                });
                continue;
            }
            Ask::InstallFile(opened, app) => {
                let _ = events.unbounded_send(Event::File(opened.clone(), crate::file::FileRead::Installing(app.clone())));
                let was = app.clone();
                let done = tokio::task::spawn_blocking(move || crate::file::install(&app))
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()));
                match done {
                    Ok(now) => {
                        tracing::info!(from = %was.path.display(), to = %now.path.display(), "AppImage installed");
                        let _ = events.unbounded_send(Event::File(opened, crate::file::FileRead::Read(Box::new(now))));
                    }
                    Err(why) => {
                        warn!(path = %was.path.display(), "AppImage not installed: {why}");
                        let _ = events.unbounded_send(Event::File(opened, crate::file::FileRead::Read(was)));
                        let _ = events.unbounded_send(Event::Failed(why));
                    }
                }
                Ask::Rescan
            }
            Ask::Trash(id) => {
                let why = tokio::task::spawn_blocking(move || trash_image(&id))
                    .await
                    .unwrap_or_else(|e| Some(e.to_string()));
                if let Some(why) = why {
                    let _ = events.unbounded_send(Event::Failed(why));
                }
                // The compositor forgets the entry once it sees the image gone.
                tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                Ask::Rescan
            }
            other => other,
        };
        let Some(ask) = side(ask, &events) else {
            continue;
        };
        if matches!(ask, Ask::Check) {
            let events = events.clone();
            tokio::task::spawn_blocking(move || {
                let _ = events.unbounded_send(Event::Images(images()));
            });
        }
        if matches!(ask, Ask::Rescan) {
            let installed = tokio::task::spawn_blocking(scan).await.unwrap_or_default();
            let _ = events.unbounded_send(Event::Installed(installed));
            let _ = events.unbounded_send(Event::Packages(packages()));
            let _ = events.unbounded_send(Event::Foreign(foreign()));
            let _ = events.unbounded_send(Event::Explicit(explicit()));
            let _ = events.unbounded_send(Event::Provided(provided()));
            let events = events.clone();
            // What a package just installed says of itself joins the catalogue.
            tokio::task::spawn_blocking(move || {
                let _ = events.unbounded_send(Event::Images(images()));
                let _ = events.unbounded_send(Event::Offers(offers()));
            });
            continue;
        }
        if let Err(why) = act(&bus, ask).await {
            let _ = events.unbounded_send(Event::Failed(why));
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn pacman_s_keyring_from_its_configuration() {
        assert_eq!(super::keyring("[options]\nArchitecture = auto\n"), std::path::Path::new("/etc/pacman.d/gnupg/pubring.kbx"));
        assert_eq!(super::keyring("[options]\nGPGDir = /k/\n"), std::path::Path::new("/k/pubring.kbx"));
    }

    #[test]
    fn a_file_no_key_signed_is_refused() {
        let dir = std::env::temp_dir().join(format!("isle-signed-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (file, sig) = (dir.join("f"), dir.join("f.sig"));
        std::fs::write(&file, "data").unwrap();
        std::fs::write(&sig, "<html>302 Found</html>").unwrap();
        let ok = super::signed(&file, &sig, "");
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(!ok);
    }

    /// `cargo test -- --ignored system_catalogue_here --nocapture`: this computer's system
    /// catalogue, after fetching what describes it.
    #[tokio::test]
    #[ignore]
    async fn system_catalogue_here() {
        println!("fetched {}", super::refresh_descriptions().await);
        let all = tokio::task::spawn_blocking(super::offers).await.unwrap();
        let system: Vec<_> = all.iter().filter(|o| o.kind == isle_catalog::catalogue::Kind::Cachyos).collect();
        println!("system offers {} apps {}", system.len(), system.iter().filter(|o| o.app).count());
        let aur: Vec<_> = all.iter().filter(|o| o.kind == isle_catalog::catalogue::Kind::Aur).map(|o| &o.name).collect();
        println!("installed AUR apps described {aur:?}");
        for name in ["faugus-launcher", "protonplus", "lact", "btrfs-assistant", "chatgpt-desktop-bin"] {
            let o = system.iter().find(|o| o.install == name);
            println!("{name}: {:?}", o.map(|o| (&o.name, o.app, &o.categories, o.description.len())));
        }
        let provided = super::provided();
        println!("provided {} e.g. vim {:?} rust {:?}", provided.len(), provided.get("vim"), provided.get("rust"));
        for name in ["heroic-games-launcher", "sunshine", "vesktop-bin", "brave-bin", "localsend", "bash", "krita"] {
            let o = system.iter().find(|o| o.install == name);
            println!("{name}: {:?}", o.map(|o| (&o.name, o.app, &o.categories, &o.icon, o.summary.chars().take(40).collect::<String>())));
        }
    }
}

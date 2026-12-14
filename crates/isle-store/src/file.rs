//! An AppImage file opened in Store: its page read from the file, and Get into `~/Applications`.

use std::path::{Path, PathBuf};

use isle_apps::appimage::{self, Registered};
use isle_catalog::catalogue::{Kind, Offer};

/// What Store knows of a file it was asked to open.
#[derive(Clone, Debug, PartialEq)]
pub enum FileRead {
    Reading,
    /// Not an AppImage, or one that could not be read.
    Unreadable,
    Read(Box<FileApp>),
    Installing(Box<FileApp>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct FileApp {
    /// Where the file is now: where it was opened, or in Applications once installed.
    pub path: PathBuf,
    /// The page's facts, as a catalogue's app would carry them.
    pub offer: Offer,
    /// The app across versions, as `Registered::app` names it.
    pub app: String,
    pub update_info: Option<String>,
    pub arch: Option<String>,
    pub size: u64,
    /// The image of the same app in Applications, this file itself once installed.
    pub installed: Option<Registered>,
}

/// What the page's button does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Get,
    /// The installed version, older than the file's or of no version Store can read.
    Update(Option<String>),
    /// Runs the installed app, by entry id; `newer` names a newer version installed.
    Open {
        id: String,
        newer: Option<String>,
    },
}

impl FileApp {
    pub fn installed_here(&self) -> bool {
        self.installed
            .as_ref()
            .is_some_and(|r| r.image == self.path)
    }

    pub fn action(&self) -> Action {
        let Some(r) = &self.installed else {
            return Action::Get;
        };
        if r.image == self.path {
            return Action::Open {
                id: r.id.clone(),
                newer: None,
            };
        }
        match (&self.offer.version, &r.version) {
            (Some(file), Some(have)) => match appimage::compare_versions(file, have) {
                std::cmp::Ordering::Greater => Action::Update(Some(have.clone())),
                std::cmp::Ordering::Equal => Action::Open {
                    id: r.id.clone(),
                    newer: None,
                },
                std::cmp::Ordering::Less => Action::Open {
                    id: r.id.clone(),
                    newer: Some(have.clone()),
                },
            },
            _ => Action::Update(r.version.clone()),
        }
    }
}

fn dirs() -> Option<(PathBuf, PathBuf)> {
    Some((
        appimage::apps_dir()?,
        appimage::data_home()?.join("applications"),
    ))
}

/// Where the icons read out of opened files are kept while Store runs.
fn icons_dir() -> PathBuf {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join(format!("isle-store-files-{}", std::process::id()))
}

/// Reads `path` as an AppImage; blocking.
pub fn read(path: &Path) -> FileRead {
    match dirs() {
        Some((apps, entries)) => read_in(path, &apps, &entries, &icons_dir()),
        None => FileRead::Unreadable,
    }
}

pub fn read_in(path: &Path, apps: &Path, entries: &Path, icons: &Path) -> FileRead {
    let Some(seen) = appimage::inspect(path, icons) else {
        return FileRead::Unreadable;
    };
    let component = seen
        .metainfo
        .as_deref()
        .and_then(|m| isle_catalog::appstream::read(m.as_bytes()).ok())
        .and_then(|all| all.into_iter().next());
    let key = |k: &str| seen.keys.get(k).filter(|v| !v.is_empty()).cloned();
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let name = key("Name")
        .or_else(|| {
            component
                .as_ref()
                .map(|c| c.name.clone())
                .filter(|n| !n.is_empty())
        })
        .unwrap_or_else(|| file_name.clone());
    let summary = key("Comment")
        .or_else(|| {
            component
                .as_ref()
                .map(|c| c.summary.clone())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_default();
    let categories = key("Categories")
        .map(|c| {
            c.split(';')
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let mut offer = Offer {
        kind: Kind::AppImage,
        id: format!("file:{}", path.display()),
        install: path.display().to_string(),
        name,
        summary,
        description: Vec::new(),
        icon: seen.icon.clone(),
        categories,
        screenshots: Vec::new(),
        licence: None,
        homepage: None,
        developer: None,
        version: seen.version.clone(),
        aur: None,
        app: true,
        verified: false,
    };
    if let Some(c) = component {
        offer.description = c.description;
        offer.screenshots = c.screenshots;
        offer.licence = c.licence;
        offer.homepage = c.homepage;
        offer.developer = c.developer;
    }
    let installed = if path.parent() == Some(apps) {
        appimage::registered(entries).remove(path)
    } else {
        appimage::same_app(entries, apps, &seen.app, path)
    };
    FileRead::Read(Box::new(FileApp {
        path: path.to_owned(),
        offer,
        app: seen.app,
        update_info: seen.update_info,
        arch: seen.arch,
        size: seen.size,
        installed,
    }))
}

/// Get or Update: the older version to the Trash, the file into Applications, then the page's
/// facts once Isle has registered it. Blocking.
pub fn install(app: &FileApp) -> Result<FileApp, String> {
    let (apps, entries) = dirs().ok_or("There is no home folder to install into.")?;
    let trash = |p: &Path| isle_fs::trash::trash(p).map(|_| ());
    install_in(
        app,
        &apps,
        &entries,
        &trash,
        std::time::Duration::from_secs(20),
    )
}

pub fn install_in(
    app: &FileApp,
    apps: &Path,
    entries: &Path,
    trash: &dyn Fn(&Path) -> std::io::Result<()>,
    wait: std::time::Duration,
) -> Result<FileApp, String> {
    if let Action::Update(_) = app.action()
        && let Some(old) = &app.installed
    {
        trash(&old.image)
            .map_err(|e| format!("Couldn't move the version installed to the Trash: {e}"))?;
    }
    let to = appimage::install(&app.path, apps)
        .map_err(|e| format!("Couldn't put it in Applications: {e}"))?;
    // The compositor registers what lands in Applications; the page turns to Open once it has.
    let until = std::time::Instant::now() + wait;
    let mut registered = None;
    while registered.is_none() && std::time::Instant::now() < until {
        registered = appimage::registered(entries).remove(&to);
        if registered.is_none() {
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }
    let mut out = app.clone();
    out.path = to;
    out.installed = registered;
    Ok(out)
}

/// The path a URI Store was opened with names, when it names a file.
pub fn path_of(uri: &str) -> Option<PathBuf> {
    let rest = uri
        .strip_prefix("file://")
        .or_else(|| uri.starts_with('/').then_some(uri))?;
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(b) = rest
                .get(i + 1..i + 3)
                .and_then(|h| u8::from_str_radix(h, 16).ok())
        {
            out.push(b);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    Some(PathBuf::from(String::from_utf8_lossy(&out).into_owned()))
}

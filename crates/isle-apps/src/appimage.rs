//! AppImages in `~/Applications` as desktop entries, read out of the image without running it
//! (`platform.md` App index 3, v1 D82). The entries and their keys are v1's, so an entry v1
//! wrote is recognised.

use std::{
    collections::HashMap,
    fs,
    io::Read,
    os::unix::fs::{MetadataExt, PermissionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU32, Ordering},
};

use tracing::{debug, warn};

const PREFIX: &str = "isle-appimage-";
/// The image the entry was written for, and its modification time and size then, so a newer
/// version dropped over the old one is read again.
const PATH_KEY: &str = "X-Isle-AppImage";
const STAMP_KEY: &str = "X-Isle-AppImage-Stamp";
/// The bundled entry's file stem, which names the same app across versions, and the version.
const STEM_KEY: &str = "X-Isle-AppImage-Entry";
const VERSION_KEY: &str = "X-Isle-AppImage-Version";
/// What is carried over from the image's own entry.
const KEEP: [&str; 10] = [
    "Name",
    "GenericName",
    "Comment",
    "Categories",
    "Keywords",
    "MimeType",
    "Terminal",
    "StartupWMClass",
    "StartupNotify",
    "NoDisplay",
];

/// Where AppImages are installed by being put there.
pub fn apps_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Applications"))
}

/// Where entries and icons are written: `$XDG_DATA_HOME`, else `~/.local/share`.
pub fn data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
}

/// The image's update information, the `.upd_info` ELF section a type 2 image carries
/// (`zsync|<url>`, `gh-releases-zsync|<owner>|<repo>|…`), read from its section headers alone.
pub fn update_info(path: &Path) -> Option<String> {
    use std::io::{Seek, SeekFrom};
    let mut f = fs::File::open(path).ok()?;
    let mut head = [0u8; 64];
    f.read_exact(&mut head).ok()?;
    if &head[..4] != b"\x7fELF" || head[4] != 2 || head[5] != 1 {
        return None;
    }
    let u16_at = |b: &[u8], o: usize| u16::from_le_bytes([b[o], b[o + 1]]) as u64;
    let u32_at = |b: &[u8], o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) as u64;
    let u64_at = |b: &[u8], o: usize| u64::from_le_bytes(b[o..o + 8].try_into().unwrap());
    let (shoff, shentsize, shnum, shstrndx) =
        (u64_at(&head, 0x28), u16_at(&head, 0x3A), u16_at(&head, 0x3C), u16_at(&head, 0x3E));
    if shentsize < 0x40 || shnum == 0 || shnum > 4096 || shstrndx >= shnum {
        return None;
    }
    let mut table = vec![0u8; (shentsize * shnum) as usize];
    f.seek(SeekFrom::Start(shoff)).ok()?;
    f.read_exact(&mut table).ok()?;
    let header = |i: u64| &table[(i * shentsize) as usize..((i + 1) * shentsize) as usize];
    let mut read = |offset: u64, size: u64| -> Option<Vec<u8>> {
        let mut out = vec![0u8; size.min(1 << 16) as usize];
        f.seek(SeekFrom::Start(offset)).ok()?;
        f.read_exact(&mut out).ok()?;
        Some(out)
    };
    let names = header(shstrndx);
    let names = read(u64_at(names, 0x18), u64_at(names, 0x20))?;
    for i in 0..shnum {
        let h = header(i);
        let at = u32_at(h, 0) as usize;
        let name = names.get(at..)?.split(|b| *b == 0).next()?;
        if name == b".upd_info" {
            let body = read(u64_at(h, 0x18), u64_at(h, 0x20))?;
            let text = String::from_utf8_lossy(&body);
            let text = text.trim_end_matches('\0').trim();
            return (!text.is_empty()).then(|| text.to_string());
        }
    }
    None
}

/// 1 or 2 for an AppImage of that type, `None` for any other file.
pub fn kind_of(path: &Path) -> Option<u8> {
    let mut head = [0u8; 16];
    fs::File::open(path).ok()?.read_exact(&mut head).ok()?;
    (head[..4] == *b"\x7fELF" && head[8..10] == *b"AI" && matches!(head[10], 1 | 2))
        .then_some(head[10])
}

/// Where a type 2 image's squashfs starts: the end of the ELF, after its section headers.
fn payload_offset(path: &Path) -> Option<u64> {
    let mut head = [0u8; 64];
    fs::File::open(path).ok()?.read_exact(&mut head).ok()?;
    let little = head[5] == 1;
    let u16_at = |at: usize| {
        let b = [head[at], head[at + 1]];
        if little {
            u16::from_le_bytes(b)
        } else {
            u16::from_be_bytes(b)
        }
    };
    let (shoff, entsize, num) = if head[4] == 2 {
        let b: [u8; 8] = head[0x28..0x30].try_into().ok()?;
        let off = if little {
            u64::from_le_bytes(b)
        } else {
            u64::from_be_bytes(b)
        };
        (off, u16_at(0x3A), u16_at(0x3C))
    } else {
        let b: [u8; 4] = head[0x20..0x24].try_into().ok()?;
        let off = if little {
            u32::from_le_bytes(b)
        } else {
            u32::from_be_bytes(b)
        };
        (off as u64, u16_at(0x2E), u16_at(0x30))
    };
    Some(shoff + entsize as u64 * num as u64)
}

/// The image's root entry and icons, unpacked into `into` by `unsquashfs` (type 2) or `bsdtar`
/// (type 1); the image itself never runs.
fn unpack(path: &Path, into: &Path) -> bool {
    let mut cmd = match kind_of(path) {
        Some(2) => {
            let Some(offset) = payload_offset(path) else {
                return false;
            };
            let mut cmd = Command::new("unsquashfs");
            cmd.args(["-no-progress", "-force", "-dest"])
                .arg(into)
                .args(["-offset", &offset.to_string()])
                .arg(path)
                .args([
                    "/*.desktop",
                    "/.DirIcon",
                    "/*.png",
                    "/*.svg",
                    "/usr/share/icons",
                    "/usr/share/metainfo",
                    "/usr/share/appdata",
                ]);
            cmd
        }
        Some(1) => {
            fs::create_dir_all(into).ok();
            let mut cmd = Command::new("bsdtar");
            cmd.args(["-x", "-f"]).arg(path).arg("-C").arg(into);
            cmd
        }
        _ => return false,
    };
    let status = cmd.stdout(Stdio::null()).stderr(Stdio::null()).status();
    matches!(status, Ok(s) if s.success()) && into.is_dir()
}

/// The `[Desktop Entry]` group's untranslated keys.
fn entry_keys(text: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut inside = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            inside = line == "[Desktop Entry]";
            continue;
        }
        if !inside || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=')
            && !k.contains('[')
        {
            out.insert(k.trim().to_owned(), v.trim().to_owned());
        }
    }
    out
}

/// The image's own entry at its root: its file stem and keys.
fn bundled_entry(root: &Path) -> (Option<String>, HashMap<String, String>) {
    let mut names: Vec<String> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.ends_with(".desktop"))
        .collect();
    names.sort();
    for name in &names {
        let keys = fs::read_to_string(root.join(name))
            .map(|t| entry_keys(&t))
            .unwrap_or_default();
        if keys.contains_key("Name") {
            return (Some(name.trim_end_matches(".desktop").to_owned()), keys);
        }
    }
    (
        names
            .first()
            .map(|n| n.trim_end_matches(".desktop").to_owned()),
        HashMap::new(),
    )
}

/// A PNG's width from its header, so its icon lands in the size directory it belongs to.
fn png_size(path: &Path) -> u32 {
    let mut head = [0u8; 24];
    match fs::File::open(path).and_then(|mut f| f.read_exact(&mut head)) {
        Ok(()) if head[..8] == *b"\x89PNG\r\n\x1a\n" => {
            u32::from_be_bytes(head[16..20].try_into().unwrap())
        }
        _ => 0,
    }
}

/// The best picture in the image for the icon its entry names, an SVG over any PNG, else its
/// `.DirIcon`.
fn bundled_icon(root: &Path, named: &str) -> Option<PathBuf> {
    let wanted = Path::new(named)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("");
    let mut found: Vec<(bool, u32, PathBuf)> = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let (Some(stem), Some(ext)) = (
                path.file_stem().and_then(|s| s.to_str()),
                path.extension().and_then(|e| e.to_str()),
            ) else {
                continue;
            };
            let ext = ext.to_lowercase();
            if !matches!(ext.as_str(), "png" | "svg")
                || (!wanted.is_empty() && stem != wanted)
                || !path.exists()
            {
                continue;
            }
            let svg = ext == "svg";
            found.push((svg, if svg { 0 } else { png_size(&path) }, path));
        }
    }
    found.sort();
    found.pop().map(|(_, _, p)| p).or_else(|| {
        let dir_icon = root.join(".DirIcon");
        dir_icon.exists().then_some(dir_icon)
    })
}

fn stamp_of(path: &Path) -> String {
    fs::metadata(path)
        .map(|m| format!("{}:{}", m.mtime(), m.size()))
        .unwrap_or_default()
}

/// A registered image: the entry written for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Registered {
    pub image: PathBuf,
    pub id: String,
    pub icon: String,
    /// The app it is across versions: its bundled entry's stem as an id carries it.
    pub app: String,
    pub version: Option<String>,
    stamp: String,
}

/// The entries written for images, by image.
pub fn registered(entries: &Path) -> HashMap<PathBuf, Registered> {
    let mut out = HashMap::new();
    for e in fs::read_dir(entries).into_iter().flatten().flatten() {
        let Ok(name) = e.file_name().into_string() else {
            continue;
        };
        let Some(id) = name
            .strip_suffix(".desktop")
            .filter(|id| id.starts_with(PREFIX))
        else {
            continue;
        };
        let keys = fs::read_to_string(e.path())
            .map(|t| entry_keys(&t))
            .unwrap_or_default();
        let Some(image) = keys.get(PATH_KEY) else {
            continue;
        };
        // An entry written before the stem was kept: its id is the slug, perhaps with a hash.
        let app = keys.get(STEM_KEY).map(|s| slug(s)).unwrap_or_else(|| {
            let bare = id.trim_start_matches(PREFIX);
            match bare.rsplit_once('-') {
                Some((head, tail)) if tail.len() == 6 && tail.chars().all(|c| c.is_ascii_hexdigit()) => head.to_owned(),
                _ => bare.to_owned(),
            }
        });
        out.insert(
            PathBuf::from(image),
            Registered {
                image: PathBuf::from(image),
                id: id.to_owned(),
                icon: keys.get("Icon").cloned().unwrap_or_default(),
                app,
                version: keys.get(VERSION_KEY).cloned().filter(|v| !v.is_empty()),
                stamp: keys.get(STAMP_KEY).cloned().unwrap_or_default(),
            },
        );
    }
    out
}

/// A stem as an entry id carries it.
fn slug(stem: &str) -> String {
    let base: String = stem
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || "_.-".contains(c) { c } else { '-' })
        .collect();
    base.trim_matches('-').to_owned()
}

/// The entry's id from the image's own name for itself, kept across versions; a second image
/// with the same name is told apart by a hash of its path.
fn id_for(entries: &Path, image: &Path, stem: &str) -> String {
    let base = slug(stem);
    let base = base.as_str();
    let mut id = format!("{PREFIX}{}", if base.is_empty() { "app" } else { base });
    let at = entries.join(format!("{id}.desktop"));
    if let Ok(text) = fs::read_to_string(&at)
        && entry_keys(&text)
            .get(PATH_KEY)
            .is_some_and(|p| Path::new(p) != image)
    {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut h = DefaultHasher::new();
        image.hash(&mut h);
        id.push_str(&format!("-{:06x}", h.finish() & 0xff_ffff));
    }
    id
}

/// The picture copied into the hicolor theme under the entry's id, so anything drawing an icon
/// by name finds it.
fn put_icon(icons: &Path, source: &Path, name: &str) -> Option<String> {
    let ext = source.extension()?.to_str()?.to_lowercase();
    let size = if ext == "png" { png_size(source) } else { 0 };
    let dir = match (ext.as_str(), size) {
        ("svg", _) => "scalable".to_owned(),
        (_, 0) => "48x48".to_owned(),
        (_, s) => format!("{s}x{s}"),
    };
    let into = icons.join(dir).join("apps");
    fs::create_dir_all(&into).ok()?;
    fs::copy(source, into.join(format!("{name}.{ext}"))).ok()?;
    Some(name.to_owned())
}

fn drop_icon(icons: &Path, name: &str) {
    if !name.starts_with(PREFIX) {
        return;
    }
    let mut stack = vec![icons.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = e.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.file_stem().and_then(|s| s.to_str()) == Some(name) {
                let _ = fs::remove_file(path);
            }
        }
    }
}

fn quoted(path: &Path) -> String {
    let p = path.to_string_lossy();
    format!("\"{}\"", p.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The image's entry as Isle's own: the same app, told to run the file where it is.
fn write_entry(
    entries: &Path,
    id: &str,
    image: &Path,
    keys: &HashMap<String, String>,
    icon: Option<&str>,
    stem: &str,
    version: Option<&str>,
) -> std::io::Result<()> {
    // What the image's Exec passes after its own command, which is a path inside the image.
    let args = keys
        .get("Exec")
        .and_then(|e| e.split_once(' '))
        .map(|(_, rest)| rest.trim())
        .filter(|r| !r.is_empty())
        .map(|r| format!(" {r}"))
        .unwrap_or_default();
    let mut lines = vec!["[Desktop Entry]".to_owned(), "Type=Application".to_owned()];
    for key in KEEP {
        if let Some(v) = keys.get(key).filter(|v| !v.is_empty()) {
            lines.push(format!("{key}={v}"));
        }
    }
    if !keys.contains_key("Name") {
        let stem = image
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        lines.push(format!("Name={stem}"));
    }
    lines.push(format!("Exec={}{args}", quoted(image)));
    // Hidden the moment the file is gone, before the next sync.
    lines.push(format!("TryExec={}", image.display()));
    lines.push(format!(
        "Icon={}",
        icon.unwrap_or("application-x-executable")
    ));
    lines.push(format!("{PATH_KEY}={}", image.display()));
    lines.push(format!("{STAMP_KEY}={}", stamp_of(image)));
    lines.push(format!("{STEM_KEY}={stem}"));
    if let Some(v) = version {
        lines.push(format!("{VERSION_KEY}={v}"));
    }
    fs::create_dir_all(entries)?;
    fs::write(
        entries.join(format!("{id}.desktop")),
        lines.join("\n") + "\n",
    )
}

fn scratch_dir() -> PathBuf {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join(format!(
        "isle-appimage-{}-{}",
        std::process::id(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    ))
}

/// Registers `image`, writing its entry under `entries` and its icon under `icons`; the
/// entry's id. Marks the image executable, as a Mac app is.
fn add(image: &Path, entries: &Path, icons: &Path) -> Option<String> {
    kind_of(image)?;
    if let Ok(meta) = fs::metadata(image) {
        let mut perms = meta.permissions();
        perms.set_mode(perms.mode() | 0o111);
        let _ = fs::set_permissions(image, perms);
    }
    let scratch = scratch_dir();
    let _ = fs::create_dir_all(&scratch);
    let read = read_image(image, &scratch.join("squashfs-root"));
    let id = id_for(entries, image, &read.stem);
    let icon = read.picture.as_deref().and_then(|p| put_icon(icons, p, &id));
    let written = write_entry(entries, &id, image, &read.keys, icon.as_deref(), &read.stem, read.version.as_deref());
    let _ = fs::remove_dir_all(&scratch);
    written.ok().map(|_| id)
}

/// What an image's payload says, unpacked under `root`.
struct Unpacked {
    stem: String,
    keys: HashMap<String, String>,
    picture: Option<PathBuf>,
    metainfo: Option<String>,
    version: Option<String>,
}

fn read_image(image: &Path, root: &Path) -> Unpacked {
    let (stem, keys, picture, metainfo) = if unpack(image, root) {
        let (stem, keys) = bundled_entry(root);
        let picture = bundled_icon(root, keys.get("Icon").map_or("", String::as_str));
        (stem, keys, picture, bundled_metainfo(root))
    } else {
        warn!(image = %image.display(), "could not read the AppImage's entry");
        (None, HashMap::new(), None, None)
    };
    let name = image.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let version = keys
        .get("X-AppImage-Version")
        .cloned()
        .filter(|v| !v.is_empty())
        .or_else(|| metainfo.as_deref().and_then(release_of))
        .or_else(|| version_in_name(&name));
    Unpacked { stem: stem.unwrap_or_else(|| name_stem(&name)), keys, picture, metainfo, version }
}

/// The first metainfo file the image ships.
fn bundled_metainfo(root: &Path) -> Option<String> {
    ["usr/share/metainfo", "usr/share/appdata"].iter().find_map(|d| {
        let mut files: Vec<PathBuf> = fs::read_dir(root.join(d))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|e| e == "xml"))
            .collect();
        files.sort();
        files.first().and_then(|p| fs::read_to_string(p).ok())
    })
}

/// The newest `<release version>` in a metainfo, which lists the newest first.
fn release_of(metainfo: &str) -> Option<String> {
    let at = metainfo.find("<release ")?;
    let tag = &metainfo[at..at + metainfo[at..].find('>')?];
    let v = tag.split("version=\"").nth(1)?.split('"').next()?;
    (!v.is_empty()).then(|| v.to_owned())
}

const ARCHES: [&str; 6] = ["x86_64", "amd64", "aarch64", "arm64", "i686", "armhf"];

fn is_version(token: &str) -> bool {
    let t = token.trim_start_matches(['v', 'V']);
    t.starts_with(|c: char| c.is_ascii_digit()) && t.contains('.')
}

/// The name's words: `Exiled-Exchange-2-1.0.101-x86_64.AppImage` as its parts before the extension.
fn name_words(name: &str) -> Vec<String> {
    let base = name.len().checked_sub(".appimage".len()).filter(|&at| name[at..].eq_ignore_ascii_case(".appimage")).map_or(name, |at| &name[..at]);
    // An architecture's name is dropped before `_` splits words, since `x86_64` has one.
    let mut base = base.to_owned();
    for arch in ARCHES {
        while let Some(at) = base.to_ascii_lowercase().find(arch) {
            base.replace_range(at..at + arch.len(), "");
        }
    }
    base.split(['-', '_']).filter(|w| !w.is_empty()).map(str::to_owned).collect()
}

/// The version a file name carries: its first word that reads as one.
fn version_in_name(name: &str) -> Option<String> {
    name_words(name).into_iter().find(|w| is_version(w)).map(|w| w.trim_start_matches(['v', 'V']).to_owned())
}

/// An image with no entry of its own is the same app by its name without version or architecture.
fn name_stem(name: &str) -> String {
    name_words(name)
        .into_iter()
        .filter(|w| !is_version(w))
        .collect::<Vec<_>>()
        .join("-")
        .to_lowercase()
}

/// What an image says about itself, read without running it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Inspected {
    /// The app it is across versions, as `Registered::app` names it.
    pub app: String,
    /// Its bundled entry's untranslated keys.
    pub keys: HashMap<String, String>,
    pub version: Option<String>,
    pub update_info: Option<String>,
    /// Its AppStream metainfo, as text.
    pub metainfo: Option<String>,
    /// Its icon, copied into the directory `inspect` was given.
    pub icon: Option<PathBuf>,
    pub size: u64,
    /// The machine its ELF header names: `x86_64`, `aarch64`.
    pub arch: Option<String>,
}

/// Reads `image` without running it, keeping its icon in `keep`; `None` for a file that is not
/// an AppImage. Blocking, so never on the main loop.
pub fn inspect(image: &Path, keep: &Path) -> Option<Inspected> {
    kind_of(image)?;
    let scratch = scratch_dir();
    let _ = fs::create_dir_all(&scratch);
    let read = read_image(image, &scratch.join("squashfs-root"));
    let icon = read.picture.as_deref().and_then(|p| {
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("png");
        let to = keep.join(format!("{}.{ext}", slug(&read.stem)));
        fs::create_dir_all(keep).ok()?;
        fs::copy(p, &to).ok().map(|_| to)
    });
    let _ = fs::remove_dir_all(&scratch);
    Some(Inspected {
        app: slug(&read.stem),
        keys: read.keys,
        version: read.version,
        update_info: update_info(image),
        metainfo: read.metainfo,
        icon,
        size: fs::metadata(image).map(|m| m.len()).unwrap_or(0),
        arch: arch_of(image),
    })
}

fn arch_of(image: &Path) -> Option<String> {
    let mut head = [0u8; 20];
    fs::File::open(image).ok()?.read_exact(&mut head).ok()?;
    let machine = u16::from_le_bytes([head[18], head[19]]);
    Some(match machine {
        0x3E => "x86_64",
        0xB7 => "aarch64",
        0x03 => "i686",
        0x28 => "armhf",
        _ => return None,
    }
    .to_owned())
}

/// The image registered from `apps` that is the same app as `app`, other than `image` itself.
pub fn same_app(entries: &Path, apps: &Path, app: &str, image: &Path) -> Option<Registered> {
    let mut found: Vec<Registered> = registered(entries)
        .into_values()
        .filter(|r| r.app == app && r.image != image && r.image.parent() == Some(apps) && r.image.exists())
        .collect();
    found.sort_by(|a, b| a.image.cmp(&b.image));
    found.into_iter().next()
}

/// The entry Isle registered for `image`, when it is one in `apps`.
pub fn entry_for(entries: &Path, apps: &Path, image: &Path) -> Option<String> {
    (image.parent() == Some(apps)).then(|| registered(entries).remove(image).map(|r| r.id)).flatten()
}

/// Puts `image` in `apps`, where it is registered: moved on one filesystem, copied from
/// another with the original kept. A different file of the same name there is not overwritten:
/// the image takes `Name 2.AppImage`. Where it now is.
pub fn install(image: &Path, apps: &Path) -> std::io::Result<PathBuf> {
    if image.parent() == Some(apps) {
        return Ok(image.to_owned());
    }
    fs::create_dir_all(apps)?;
    let name = image.file_name().ok_or_else(|| std::io::Error::other("the file has no name"))?;
    let to = free_name(apps, Path::new(name));
    match fs::rename(image, &to) {
        Ok(()) => Ok(to),
        Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => {
            // Copied under a name sync passes over, then named once whole.
            let part = apps.join(format!(".{}.part", to.file_name().unwrap_or_default().to_string_lossy()));
            fs::copy(image, &part)?;
            fs::rename(&part, &to)?;
            Ok(to)
        }
        Err(e) => Err(e),
    }
}

fn free_name(apps: &Path, name: &Path) -> PathBuf {
    let first = apps.join(name);
    if !first.exists() {
        return first;
    }
    let stem = name.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = name.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    (2..)
        .map(|n| apps.join(format!("{stem} {n}.{ext}")))
        .find(|p| !p.exists())
        .unwrap_or(first)
}

/// Orders two versions by their numbers, part by part: `1.0.100` before `1.0.101`.
pub fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let parts = |v: &str| -> Vec<u64> {
        v.trim_start_matches(['v', 'V'])
            .split(|c: char| !c.is_ascii_digit())
            .filter(|p| !p.is_empty())
            .map(|p| p.parse().unwrap_or(u64::MAX))
            .collect()
    };
    parts(a).cmp(&parts(b))
}

fn forget(known: &Registered, entries: &Path, icons: &Path) {
    let _ = fs::remove_file(entries.join(format!("{}.desktop", known.id)));
    drop_icon(icons, &known.icon);
}

/// What a sync changed, by entry id.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Synced {
    pub added: Vec<String>,
    pub removed: Vec<String>,
}

/// An image Isle registers: named `*.AppImage`, so a copy kept beside it (`.bak`, or the
/// `.zs-old` appimageupdatetool leaves) is not a second app.
fn is_image(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("appimage"))
        && path.is_file()
        && kind_of(path).is_some()
}

/// Registers what is in `apps` and forgets what is gone, writing entries under `entries` and
/// icons under `icons`. Blocking, so never on the main loop.
pub fn sync(apps: &Path, entries: &Path, icons: &Path) -> Synced {
    let known = registered(entries);
    let mut here: Vec<PathBuf> = fs::read_dir(apps)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| is_image(p))
        .collect();
    here.sort();
    let mut synced = Synced::default();
    // Gone first, so a new version that replaced an old one takes its id back.
    for (image, was) in &known {
        if !here.contains(image) && image.parent() == Some(apps) {
            forget(was, entries, icons);
            synced.removed.push(was.id.clone());
        }
    }
    for image in &here {
        if let Some(was) = known.get(image) {
            if was.stamp == stamp_of(image) {
                continue;
            }
            forget(was, entries, icons);
        }
        if let Some(id) = add(image, entries, icons) {
            debug!(id, "AppImage registered");
            synced.added.push(id);
        }
    }
    synced
}

#[cfg(test)]
mod tests {
    /// A 64-bit ELF with a section-name table and the given sections, as an image carries
    /// its update information.
    fn elf(sections: &[(&str, &[u8])]) -> Vec<u8> {
        let mut names = vec![0u8];
        let mut name_at = Vec::new();
        for (name, _) in sections.iter().chain([(".shstrtab", &[][..])].iter()) {
            name_at.push(names.len() as u32);
            names.extend_from_slice(name.as_bytes());
            names.push(0);
        }
        let mut body = vec![0u8; 64];
        let mut placed = Vec::new();
        for (_, data) in sections {
            placed.push((body.len() as u64, data.len() as u64));
            body.extend_from_slice(data);
        }
        placed.push((body.len() as u64, names.len() as u64));
        body.extend_from_slice(&names);
        let shoff = body.len() as u64;
        body.extend_from_slice(&[0u8; 64]);
        for (i, (offset, size)) in placed.iter().enumerate() {
            let mut h = [0u8; 64];
            h[0..4].copy_from_slice(&name_at[i].to_le_bytes());
            h[0x18..0x20].copy_from_slice(&offset.to_le_bytes());
            h[0x20..0x28].copy_from_slice(&size.to_le_bytes());
            body.extend_from_slice(&h);
        }
        let shnum = placed.len() as u16 + 1;
        body[0..4].copy_from_slice(b"\x7fELF");
        body[4] = 2;
        body[5] = 1;
        body[0x28..0x30].copy_from_slice(&shoff.to_le_bytes());
        body[0x3A..0x3C].copy_from_slice(&64u16.to_le_bytes());
        body[0x3C..0x3E].copy_from_slice(&shnum.to_le_bytes());
        body[0x3E..0x40].copy_from_slice(&(shnum - 1).to_le_bytes());
        body
    }

    #[test]
    fn an_image_s_update_information() {
        let dir = std::env::temp_dir().join(format!("isle-appimage-upd-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut info = b"gh-releases-zsync|owner|app|latest|App-*x86_64.AppImage.zsync".to_vec();
        info.resize(1024, 0);
        let with = dir.join("with.AppImage");
        fs::write(&with, elf(&[(".text", b"code"), (".upd_info", &info)])).unwrap();
        assert_eq!(
            update_info(&with).as_deref(),
            Some("gh-releases-zsync|owner|app|latest|App-*x86_64.AppImage.zsync")
        );
        let empty = dir.join("empty.AppImage");
        fs::write(&empty, elf(&[(".upd_info", &[0u8; 512])])).unwrap();
        assert_eq!(update_info(&empty), None);
        let plain = dir.join("plain");
        fs::write(&plain, b"not an elf at all, just text that is long enough to read a header from it").unwrap();
        assert_eq!(update_info(&plain), None);
        fs::remove_dir_all(dir).unwrap();
    }

    use super::*;

    /// An ELF header marked as a type 2 AppImage whose section headers end at 64, then
    /// `payload`.
    fn image(payload: &[u8]) -> Vec<u8> {
        let mut head = vec![0u8; 64];
        head[..4].copy_from_slice(b"\x7fELF");
        head[4] = 2;
        head[5] = 1;
        head[8..11].copy_from_slice(b"AI\x02");
        head[0x28..0x30].copy_from_slice(&64u64.to_le_bytes());
        head.extend_from_slice(payload);
        head
    }

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("isle-appimage-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_header_says_what_it_is() {
        let dir = temp("kind");
        fs::write(dir.join("a"), image(b"")).unwrap();
        fs::write(dir.join("b"), b"#!/bin/sh\n").unwrap();
        assert_eq!(kind_of(&dir.join("a")), Some(2));
        assert_eq!(kind_of(&dir.join("b")), None);
        assert_eq!(payload_offset(&dir.join("a")), Some(64));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_image_becomes_an_entry_and_goes_with_it() {
        if Command::new("mksquashfs").arg("-version").output().is_err() {
            eprintln!("mksquashfs missing; skipped");
            return;
        }
        let dir = temp("sync");
        let (src, apps, entries, icons) = (
            dir.join("src"),
            dir.join("Applications"),
            dir.join("applications"),
            dir.join("icons"),
        );
        fs::create_dir_all(&src).unwrap();
        fs::create_dir_all(&apps).unwrap();
        fs::write(src.join("tool.desktop"), "[Desktop Entry]\nType=Application\nName=Tool\nName[fr]=Outil\nExec=tool %U\nIcon=tool\nCategories=Utility;\n").unwrap();
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend_from_slice(&128u32.to_be_bytes());
        png.extend_from_slice(&128u32.to_be_bytes());
        fs::write(src.join("tool.png"), png).unwrap();
        let squash = dir.join("payload.squashfs");
        let made = Command::new("mksquashfs")
            .arg(&src)
            .arg(&squash)
            .args(["-quiet", "-noappend", "-all-root"])
            .status()
            .unwrap();
        assert!(made.success());
        let image_path = apps.join("Tool-1.0.AppImage");
        fs::write(&image_path, image(&fs::read(&squash).unwrap())).unwrap();
        // A copy kept beside it is not a second app.
        fs::copy(&image_path, apps.join("Tool-1.0.AppImage.bak")).unwrap();
        fs::copy(&image_path, apps.join("Tool-1.0.AppImage.zs-old")).unwrap();

        let synced = sync(&apps, &entries, &icons);
        assert_eq!(synced.added, ["isle-appimage-tool"]);
        let written = fs::read_to_string(entries.join("isle-appimage-tool.desktop")).unwrap();
        let entry = crate::parse_in("isle-appimage-tool", &written, &[]).unwrap();
        assert_eq!(entry.name, "Tool");
        assert_eq!(
            entry.exec.as_deref(),
            Some(format!("\"{}\" %U", image_path.display()).as_str())
        );
        assert_eq!(entry.icon.as_deref(), Some("isle-appimage-tool"));
        assert_eq!(entry.categories, ["Utility"]);
        assert!(icons.join("128x128/apps/isle-appimage-tool.png").exists());
        assert!(fs::metadata(&image_path).unwrap().permissions().mode() & 0o111 != 0);

        assert_eq!(sync(&apps, &entries, &icons), Synced::default());

        fs::remove_file(&image_path).unwrap();
        let synced = sync(&apps, &entries, &icons);
        assert_eq!(synced.removed, ["isle-appimage-tool"]);
        assert!(!entries.join("isle-appimage-tool.desktop").exists());
        assert!(!icons.join("128x128/apps/isle-appimage-tool.png").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    /// A type 2 image of an app with the given entry, version and metainfo, at `at`.
    fn tool_image(dir: &Path, at: &Path, version: &str, metainfo: Option<&str>) -> bool {
        if Command::new("mksquashfs").arg("-version").output().is_err() {
            return false;
        }
        let src = dir.join(format!("src-{version}"));
        let _ = fs::remove_dir_all(&src);
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("tool.desktop"), format!("[Desktop Entry]\nType=Application\nName=Tool\nComment=Does things\nExec=tool\nIcon=tool\nX-AppImage-Version={version}\n")).unwrap();
        fs::write(src.join("tool.svg"), "<svg/>").unwrap();
        if let Some(m) = metainfo {
            fs::create_dir_all(src.join("usr/share/metainfo")).unwrap();
            fs::write(src.join("usr/share/metainfo/org.example.Tool.metainfo.xml"), m).unwrap();
        }
        let squash = dir.join(format!("payload-{version}.squashfs"));
        let made = Command::new("mksquashfs").arg(&src).arg(&squash).args(["-quiet", "-noappend", "-all-root"]).status().unwrap();
        assert!(made.success());
        let mut bytes = image(&fs::read(&squash).unwrap());
        bytes[18..20].copy_from_slice(&0x3Eu16.to_le_bytes());
        fs::write(at, bytes).unwrap();
        true
    }

    #[test]
    fn an_image_is_read_without_running_it() {
        let dir = temp("inspect");
        let at = dir.join("Tool-2.1-x86_64.AppImage");
        if !tool_image(&dir, &at, "2.1", Some("<component><id>org.example.Tool</id><name>Tool</name></component>")) {
            eprintln!("mksquashfs missing; skipped");
            return;
        }
        let keep = dir.join("keep");
        let read = inspect(&at, &keep).unwrap();
        assert_eq!(read.app, "tool");
        assert_eq!(read.keys.get("Comment").map(String::as_str), Some("Does things"));
        assert_eq!(read.version.as_deref(), Some("2.1"));
        assert!(read.metainfo.unwrap().contains("org.example.Tool"));
        assert_eq!(read.icon, Some(keep.join("tool.svg")));
        assert_eq!(read.arch.as_deref(), Some("x86_64"));
        assert!(read.size > 0);
        let plain = dir.join("Not.AppImage");
        fs::write(&plain, b"#!/bin/sh\necho hello, this is not an image at all\n").unwrap();
        assert_eq!(inspect(&plain, &keep), None);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_name_says_the_version_and_the_app() {
        assert_eq!(version_in_name("Exiled-Exchange-2-1.0.101.AppImage").as_deref(), Some("1.0.101"));
        assert_eq!(version_in_name("App_v3.2_x86_64.AppImage").as_deref(), Some("3.2"));
        assert_eq!(version_in_name("Cairn.AppImage"), None);
        assert_eq!(name_stem("Exiled-Exchange-2-1.0.101-x86_64.AppImage"), "exiled-exchange-2");
        assert_eq!(name_stem("Exiled-Exchange-2-1.0.100.AppImage"), "exiled-exchange-2");
        assert_eq!(release_of(r#"<releases><release version="1.4" date="x"/><release version="1.3"/></releases>"#).as_deref(), Some("1.4"));
        use std::cmp::Ordering::*;
        assert_eq!(compare_versions("1.0.100", "1.0.101"), Less);
        assert_eq!(compare_versions("1.10", "1.9"), Greater);
        assert_eq!(compare_versions("v2.0", "2.0"), Equal);
    }

    #[test]
    fn the_same_app_is_found_across_versions() {
        let dir = temp("same");
        let (apps, entries, icons) = (dir.join("Applications"), dir.join("applications"), dir.join("icons"));
        fs::create_dir_all(&apps).unwrap();
        let old = apps.join("Tool-1.0.AppImage");
        if !tool_image(&dir, &old, "1.0", None) {
            eprintln!("mksquashfs missing; skipped");
            return;
        }
        sync(&apps, &entries, &icons);
        let new = dir.join("Tool-1.1.AppImage");
        tool_image(&dir, &new, "1.1", None);
        let read = inspect(&new, &dir.join("keep")).unwrap();
        let installed = same_app(&entries, &apps, &read.app, &new).unwrap();
        assert_eq!(installed.image, old);
        assert_eq!(installed.version.as_deref(), Some("1.0"));
        assert_eq!(same_app(&entries, &apps, "other", &new), None);
        assert_eq!(entry_for(&entries, &apps, &old).as_deref(), Some("isle-appimage-tool"));
        assert_eq!(entry_for(&entries, &apps, &new), None);
        // An update: the old image gone and the new one in, seen by one sync.
        fs::remove_file(&old).unwrap();
        install(&new, &apps).unwrap();
        sync(&apps, &entries, &icons);
        assert_eq!(entry_for(&entries, &apps, &apps.join("Tool-1.1.AppImage")).as_deref(), Some("isle-appimage-tool"));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_entry_written_before_the_stem_was_kept_is_still_its_app() {
        let dir = temp("old-entry");
        fs::write(dir.join("isle-appimage-tool-0a1b2c.desktop"), "[Desktop Entry]\nName=Tool\nX-Isle-AppImage=/a/Tool.AppImage\n").unwrap();
        fs::write(dir.join("isle-appimage-cairn.desktop"), "[Desktop Entry]\nName=Cairn\nX-Isle-AppImage=/a/Cairn.AppImage\n").unwrap();
        let all = registered(&dir);
        assert_eq!(all[Path::new("/a/Tool.AppImage")].app, "tool");
        assert_eq!(all[Path::new("/a/Cairn.AppImage")].app, "cairn");
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn install_moves_and_keeps_another_file_of_the_same_name() {
        let dir = temp("install");
        let apps = dir.join("Applications");
        let from = dir.join("Downloads");
        fs::create_dir_all(&from).unwrap();
        fs::write(from.join("Tool.AppImage"), b"new").unwrap();
        let to = install(&from.join("Tool.AppImage"), &apps).unwrap();
        assert_eq!(to, apps.join("Tool.AppImage"));
        assert!(!from.join("Tool.AppImage").exists());
        fs::write(from.join("Tool.AppImage"), b"another").unwrap();
        let to = install(&from.join("Tool.AppImage"), &apps).unwrap();
        assert_eq!(to, apps.join("Tool 2.AppImage"));
        assert_eq!(fs::read(&to).unwrap(), b"another");
        assert_eq!(install(&to, &apps).unwrap(), to);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn install_copies_from_another_filesystem() {
        let shm = Path::new("/dev/shm");
        let dir = temp("install-across");
        let (Ok(a), Ok(b)) = (fs::metadata(shm), fs::metadata(&dir)) else {
            eprintln!("no /dev/shm; skipped");
            return;
        };
        if a.dev() == b.dev() {
            eprintln!("/dev/shm is on the temp directory's filesystem; skipped");
            return;
        }
        let from = shm.join(format!("isle-appimage-across-{}.AppImage", std::process::id()));
        fs::write(&from, b"image").unwrap();
        let to = install(&from, &dir.join("Applications")).unwrap();
        assert_eq!(fs::read(&to).unwrap(), b"image");
        assert!(from.exists(), "the original is kept");
        assert!(fs::read_dir(dir.join("Applications")).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().ends_with(".part")));
        fs::remove_file(from).unwrap();
        fs::remove_dir_all(dir).unwrap();
    }
}

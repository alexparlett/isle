//! Installed apps themed from Isle's tokens: templates rendered into their files (`platform.md`
//! Theming installed apps).

pub mod own;
pub mod render;

use std::{
    path::{Path, PathBuf},
    process::Command,
};

use isle_tokens::Mode;
use own::{Key, KeyStyle, Outcome, Owner};
pub use render::{Context, RenderError, render};

/// Where the package installs the templates.
pub const TEMPLATES: &str = "/usr/share/isle/templates";

/// The user's directories the targets live in.
#[derive(Clone, Debug)]
pub struct Home {
    pub home: PathBuf,
    pub config: PathBuf,
    pub data: PathBuf,
    /// The system's shared data, where installed themes are looked for.
    pub share: PathBuf,
}

impl Home {
    pub fn at(home: &Path) -> Self {
        Self {
            home: home.to_owned(),
            config: home.join(".config"),
            data: home.join(".local/share"),
            share: PathBuf::from("/usr/share"),
        }
    }

    /// From `HOME` and the XDG variables.
    pub fn from_env() -> Option<Self> {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        let xdg = |var: &str, fallback: &str| {
            std::env::var_os(var)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
                .unwrap_or_else(|| home.join(fallback))
        };
        Some(Self {
            config: xdg("XDG_CONFIG_HOME", ".config"),
            data: xdg("XDG_DATA_HOME", ".local/share"),
            share: PathBuf::from("/usr/share"),
            home,
        })
    }
}

/// What the targets need of the running desktop beyond files: gsettings, and the signal
/// that has kitty read its configuration again.
pub trait Desktop {
    fn get(&self, schema: &str, key: &str) -> Option<String>;
    fn set(&mut self, schema: &str, key: &str, value: &str) -> Result<(), String>;
    fn reset(&mut self, schema: &str, key: &str);
    fn reload_kitty(&mut self);
}

/// The real desktop: the `gsettings` tool and the user's kitty processes.
pub struct System;

impl Desktop for System {
    fn get(&self, schema: &str, key: &str) -> Option<String> {
        let out = Command::new("gsettings")
            .args(["get", schema, key])
            .output()
            .ok()?;
        out.status
            .success()
            .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
    }

    fn set(&mut self, schema: &str, key: &str, value: &str) -> Result<(), String> {
        let out = Command::new("gsettings")
            .args(["set", schema, key, value])
            .output()
            .map_err(|e| e.to_string())?;
        if out.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
        }
    }

    fn reset(&mut self, schema: &str, key: &str) {
        let _ = Command::new("gsettings")
            .args(["reset", schema, key])
            .status();
    }

    /// Signals the kitty processes whose `HOME` is this one's: a scratch home's render
    /// leaves the user's terminals alone.
    fn reload_kitty(&mut self) {
        let home = std::env::var_os("HOME").unwrap_or_default();
        let mut wanted = b"HOME=".to_vec();
        wanted.extend_from_slice(std::os::unix::ffi::OsStrExt::as_bytes(home.as_os_str()));
        let Ok(dir) = std::fs::read_dir("/proc") else {
            return;
        };
        for entry in dir.flatten() {
            let Some(pid) = entry
                .file_name()
                .to_str()
                .and_then(|n| n.parse::<i32>().ok())
            else {
                continue;
            };
            let comm = std::fs::read_to_string(entry.path().join("comm")).unwrap_or_default();
            if comm.trim() != "kitty" {
                continue;
            }
            let environ = std::fs::read(entry.path().join("environ")).unwrap_or_default();
            if environ.split(|b| *b == 0).any(|v| v == wanted.as_slice()) {
                unsafe { libc::kill(pid, libc::SIGUSR1) };
            }
        }
    }
}

/// What one render did: files written, targets passed over for a file of the user's, and
/// targets that failed and wrote nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Report {
    pub written: Vec<PathBuf>,
    pub skipped: Vec<(String, PathBuf)>,
    pub failed: Vec<(String, String)>,
}

impl Report {
    fn note(&mut self, target: &str, result: std::io::Result<Outcome>) {
        match result {
            Ok(Outcome::Written) => {}
            Ok(Outcome::Unchanged) => {}
            Ok(Outcome::Skipped(path)) => self.skipped.push((target.to_owned(), path)),
            Err(e) => self.failed.push((target.to_owned(), e.to_string())),
        }
    }

    fn wrote(&mut self, target: &str, path: &Path, result: std::io::Result<Outcome>) -> bool {
        let written = matches!(result, Ok(Outcome::Written));
        if written {
            self.written.push(path.to_owned());
        }
        self.note(target, result);
        written
    }
}

fn template(dir: &Path, name: &str) -> Result<String, String> {
    std::fs::read_to_string(dir.join(name)).map_err(|e| format!("template {name}: {e}"))
}

fn rendered(dir: &Path, name: &str, context: &Context) -> Result<String, String> {
    render(&template(dir, name)?, context).map_err(|e| format!("template {name}: {e}"))
}

/// The traffic lights' glyphs, under `glyphs/` in the templates.
const GLYPHS: [&str; 3] = ["close", "minimise", "zoom"];

/// Renders the glyphs for `context` and sets each as `glyph-<name>`, on one line for an
/// inline image.
fn glyphs(templates: &Path, context: &mut Context) -> Result<Vec<(&'static str, String)>, String> {
    let mut out = Vec::new();
    for name in GLYPHS {
        let svg = rendered(templates, &format!("glyphs/{name}.svg"), context)?;
        let line = svg.lines().map(str::trim).collect::<String>();
        context.set(&format!("glyph-{name}"), &line);
        out.push((name, line));
    }
    Ok(out)
}

fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Dark => "dark",
        Mode::Light => "light",
    }
}

/// The GTK 3 theme's two spellings for `mode`: switching between them reloads the theme in
/// running apps when its colours change but its appearance does not.
fn gtk3_names(mode: Mode) -> [String; 2] {
    let base = format!("Isle-{}", mode_name(mode));
    [base.clone(), format!("{base}-2")]
}

/// What a GTK 3 theme of Isle's builds on: adw-gtk3 for `mode` where it is installed, else
/// GTK's own Adwaita.
fn gtk3_base(home: &Home, mode: Mode) -> String {
    let name = match mode {
        Mode::Dark => "adw-gtk3-dark",
        Mode::Light => "adw-gtk3",
    };
    let file = home.share.join("themes").join(name).join("gtk-3.0/gtk.css");
    if file.is_file() {
        file.to_string_lossy().into_owned()
    } else {
        let variant = if mode == Mode::Dark { "-dark" } else { "" };
        format!("resource:///org/gtk/libgtk/theme/Adwaita/gtk-contained{variant}.css")
    }
}

/// Whether an icon or cursor theme of `name` is installed for the user or the system.
fn installed_icons(home: &Home, name: Option<&String>) -> bool {
    let Some(name) = name else { return false };
    [
        home.share.join("icons"),
        home.data.join("icons"),
        home.home.join(".icons"),
    ]
    .iter()
    .any(|dir| dir.join(name).join("index.theme").is_file())
}

fn unquote(value: &str) -> &str {
    value.trim().trim_matches('\'')
}

fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim(), b.trim());
    match (a.parse::<f64>(), b.parse::<f64>()) {
        (Ok(x), Ok(y)) => (x - y).abs() < 1e-6,
        _ => a == b,
    }
}

/// A rendered key file as sections of keys.
fn sections(text: &str) -> Vec<(Option<String>, Vec<Key>)> {
    let mut out: Vec<(Option<String>, Vec<Key>)> = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        if let Some(name) = t.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            out.push((Some(name.to_owned()), Vec::new()));
            continue;
        }
        let Some((k, v)) = t.split_once('=') else {
            continue;
        };
        if out.is_empty() {
            out.push((None, Vec::new()));
        }
        out.last_mut().unwrap().1.push(Key {
            name: k.trim().to_owned(),
            value: v.trim().to_owned(),
            replaces: Vec::new(),
        });
    }
    out
}

/// One gsettings key from the rendered `gsettings` template.
struct Setting {
    schema: String,
    key: String,
    value: String,
}

fn settings(text: &str) -> Vec<Setting> {
    text.lines()
        .filter_map(|l| {
            let mut parts = l.trim().splitn(3, ' ');
            Some(Setting {
                schema: parts.next()?.to_owned(),
                key: parts.next()?.to_owned(),
                value: parts.next()?.to_owned(),
            })
        })
        .collect()
}

/// The paths of Isle's whole files, by target.
struct Paths {
    gtk4: PathBuf,
    gtk3_settings: PathBuf,
    gtk4_settings: PathBuf,
    kdeglobals: PathBuf,
    kitty: PathBuf,
    kitty_conf: PathBuf,
    btop: PathBuf,
    btop_conf: PathBuf,
    zathura: PathBuf,
    zathurarc: PathBuf,
    fontconfig: PathBuf,
    cursor: PathBuf,
}

impl Paths {
    fn of(home: &Home) -> Self {
        let c = &home.config;
        Self {
            gtk4: c.join("gtk-4.0/gtk.css"),
            gtk3_settings: c.join("gtk-3.0/settings.ini"),
            gtk4_settings: c.join("gtk-4.0/settings.ini"),
            kdeglobals: c.join("kdeglobals"),
            kitty: c.join("kitty/isle.conf"),
            kitty_conf: c.join("kitty/kitty.conf"),
            btop: c.join("btop/themes/isle.theme"),
            btop_conf: c.join("btop/btop.conf"),
            zathura: c.join("zathura/isle"),
            zathurarc: c.join("zathura/zathurarc"),
            fontconfig: c.join("fontconfig/conf.d/50-isle.conf"),
            cursor: home.home.join(".icons/default/index.theme"),
        }
    }

    fn theme(home: &Home, name: &str) -> PathBuf {
        home.data.join("themes").join(name).join("gtk-3.0/gtk.css")
    }
}

fn btop_key() -> Key {
    Key {
        name: "color_theme".into(),
        value: "isle".into(),
        replaces: vec!["Default".into(), "TTY".into()],
    }
}

/// The flags files to write: Chromium's, Electron's, and each one a launcher in `bin` reads.
pub fn flags_files(bin: &[PathBuf]) -> Vec<String> {
    let mut names = vec!["chromium".to_owned(), "electron".to_owned()];
    for dir in bin {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = std::fs::metadata(entry.path()) else {
                continue;
            };
            if !meta.is_file() || meta.len() > 256 * 1024 {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(entry.path()) else {
                continue;
            };
            if !text.starts_with("#!") {
                continue;
            }
            for name in readers(&text) {
                if !names.contains(&name) {
                    names.push(name);
                }
            }
        }
    }
    names
}

/// The `<name>-flags.conf` files a launcher script reads.
fn readers(script: &str) -> Vec<String> {
    let assigned = script.lines().find_map(|l| {
        l.trim()
            .strip_prefix("name=")
            .map(|v| v.trim_matches(['"', '\'']).to_owned())
    });
    let mut out = Vec::new();
    let mut rest = script;
    while let Some(at) = rest.find("-flags.conf") {
        let before = &rest[..at];
        let start = before
            .rfind(|c: char| !(c.is_ascii_alphanumeric() || "_.-${}".contains(c)))
            .map_or(0, |i| i + 1);
        let word = before[start..].trim_start_matches(['{', '}']);
        let word = word.rsplit('/').next().unwrap_or(word);
        let name = match word {
            "${name}" | "$name" => assigned.clone(),
            w if !w.is_empty() && !w.contains('$') && !w.contains(['{', '}']) => Some(w.to_owned()),
            _ => None,
        };
        if let Some(n) = name
            && !out.contains(&n)
        {
            out.push(n);
        }
        rest = &rest[at + "-flags.conf".len()..];
    }
    out
}

/// Renders every target into `home` from `templates`, and sets the desktop's keys.
pub fn apply(
    templates: &Path,
    home: &Home,
    context: &Context,
    flags: &[String],
    desktop: &mut dyn Desktop,
) -> Report {
    let mut report = Report::default();
    let mut context = context.clone();
    let paths = Paths::of(home);
    let mode = if context.current.get("mode").map(String::as_str) == Some("light") {
        Mode::Light
    } else {
        Mode::Dark
    };

    // GTK 3: both appearances' themes, each under both spellings.
    let mut theme_changed = false;
    for m in [Mode::Dark, Mode::Light] {
        let mut c = context.for_mode(m);
        c.set("gtk3-base", &gtk3_base(home, m));
        let theme = glyphs(templates, &mut c)
            .and_then(|g| rendered(templates, "gtk-3.0/gtk.css", &c).map(|t| (g, t)));
        match theme {
            Ok((glyphs, text)) => {
                for name in gtk3_names(m) {
                    let path = Paths::theme(home, &name);
                    let Some(dir) = path.parent() else { continue };
                    // The glyphs first, so a reload the stylesheet sets off finds them.
                    for (glyph, svg) in &glyphs {
                        let file = dir.join("assets").join(format!("{glyph}.svg"));
                        let svg = format!("<!-- {} from its tokens. -->\n{svg}\n", own::MARKER);
                        theme_changed |=
                            report.wrote("GTK 3", &file, own::file(&file, &svg)) && m == mode;
                    }
                    let wrote = report.wrote("GTK 3", &path, own::file(&path, &text));
                    theme_changed |= wrote && m == mode;
                }
            }
            Err(e) => report.failed.push(("GTK 3".into(), e)),
        }
    }
    let [base, alt] = gtk3_names(mode);
    let current = desktop
        .get("org.gnome.desktop.interface", "gtk-theme")
        .map(|v| unquote(&v).to_owned())
        .unwrap_or_default();
    let name = if current == base || current == alt {
        match (theme_changed, current == base) {
            (true, true) => alt,
            (true, false) => base,
            (false, _) => current,
        }
    } else {
        base
    };
    context.set("gtk-theme", &name);

    // GTK 4: one file with both appearances, so a switch is live.
    let gtk4 = (|| {
        let mut context = context.clone();
        glyphs(templates, &mut context)?;
        let head = rendered(templates, "gtk-4.0/gtk.css", &context)?;
        let dark = rendered(
            templates,
            "gtk-4.0/colours.css",
            &context.for_mode(Mode::Dark),
        )?;
        let light = rendered(
            templates,
            "gtk-4.0/colours.css",
            &context.for_mode(Mode::Light),
        )?;
        let indent = |t: &str| {
            t.lines()
                .map(|l| {
                    if l.is_empty() {
                        String::new()
                    } else {
                        format!("  {l}")
                    }
                })
                .collect::<Vec<_>>()
                .join("\n")
        };
        Ok::<_, String>(format!(
            "{head}\n@media (prefers-color-scheme: dark) {{\n{}\n}}\n\n@media (prefers-color-scheme: light) {{\n{}\n}}\n",
            indent(&dark),
            indent(&light)
        ))
    })();
    match gtk4 {
        Ok(text) => {
            report.wrote("GTK 4", &paths.gtk4, own::file(&paths.gtk4, &text));
        }
        Err(e) => report.failed.push(("GTK 4".into(), e)),
    }

    // Key files: both GTKs' settings.ini and KDE's kdeglobals.
    for (target, name, path) in [
        ("GTK 3", "gtk-3.0/settings.ini", &paths.gtk3_settings),
        ("GTK 4", "gtk-4.0/settings.ini", &paths.gtk4_settings),
        ("Qt", "kdeglobals", &paths.kdeglobals),
    ] {
        match rendered(templates, name, &context) {
            Ok(text) => {
                for (section, keys) in sections(&text) {
                    let result = own::keys(path, section.as_deref(), &keys, KeyStyle::Ini);
                    report.wrote(target, path, result);
                }
            }
            Err(e) => report.failed.push((target.into(), e)),
        }
    }

    // Whole files of Isle's.
    let files: [(&str, &str, &PathBuf); 5] = [
        ("kitty", "kitty/isle.conf", &paths.kitty),
        ("btop", "btop/isle.theme", &paths.btop),
        ("zathura", "zathura/isle", &paths.zathura),
        ("Fonts", "fontconfig/50-isle.conf", &paths.fontconfig),
        ("Cursor", "cursor.theme", &paths.cursor),
    ];
    let mut kitty_changed = false;
    for (target, name, path) in files {
        // An index naming a cursor theme that is not installed would hide the system's.
        if target == "Cursor" && !installed_icons(home, context.current.get("icon-cursor")) {
            if own::owner(path) == Owner::Isle {
                report.wrote(target, path, own::retire(path));
            }
            continue;
        }
        match rendered(templates, name, &context) {
            Ok(text) => {
                let wrote = report.wrote(target, path, own::file(path, &text));
                kitty_changed |= wrote && target == "kitty";
            }
            Err(e) => report.failed.push((target.into(), e)),
        }
    }

    // The user's own files, which name Isle's.
    if own::owner(&paths.kitty) != Owner::User {
        let r = own::block(&paths.kitty_conf, "#", &["include isle.conf".into()]);
        report.wrote("kitty", &paths.kitty_conf, r);
    }
    if own::owner(&paths.zathura) != Owner::User {
        let r = own::block(&paths.zathurarc, "#", &["include isle".into()]);
        report.wrote("zathura", &paths.zathurarc, r);
    }
    if own::owner(&paths.btop) != Owner::User {
        let r = own::keys(&paths.btop_conf, None, &[btop_key()], KeyStyle::Quoted);
        report.wrote("btop", &paths.btop_conf, r);
    }
    if kitty_changed {
        desktop.reload_kitty();
    }

    // Flags files.
    match rendered(templates, "flags.conf", &context) {
        Ok(text) => {
            for name in flags {
                let path = home.config.join(format!("{name}-flags.conf"));
                report.wrote("Flags", &path, own::file(&path, &text));
            }
        }
        Err(e) => report.failed.push(("Flags".into(), e)),
    }

    // What v1 rendered that nothing reads now.
    retire_v1(home, &mut report);

    // gsettings, last, so the GTK 3 theme a name points at is already written.
    match rendered(templates, "gsettings", &context) {
        Ok(text) => {
            for s in settings(&text) {
                let now = desktop.get(&s.schema, &s.key);
                if now.as_deref().is_some_and(|n| same(n, &s.value)) {
                    continue;
                }
                if let Err(e) = desktop.set(&s.schema, &s.key, &s.value) {
                    tracing::debug!(schema = s.schema, key = s.key, "gsettings: {e}");
                }
            }
        }
        Err(e) => report.failed.push(("GTK".into(), e)),
    }
    report
}

/// Removes v1's GTK 3 colours, which would hide the theme's, and its qt6ct files, which
/// nothing reads once Qt's platform theme is not qt6ct.
fn retire_v1(home: &Home, report: &mut Report) {
    let gtk3 = home.config.join("gtk-3.0/gtk.css");
    if own::owner(&gtk3) == Owner::V1 {
        report.wrote("GTK 3", &gtk3, own::retire(&gtk3));
    }
    let qt = home.config.join("qt6ct/qt6ct.conf");
    let named = std::fs::read_to_string(&qt).is_ok_and(|t| {
        t.lines()
            .any(|l| l.trim() == "color_scheme_path=~/.config/qt6ct/colors/isle.conf")
    });
    if named {
        for path in [qt, home.config.join("qt6ct/colors/isle.conf")] {
            let r = std::fs::remove_file(&path).map(|()| Outcome::Written);
            report.wrote("Qt", &path, r);
        }
    }
}

/// Takes every file, block and key of Isle's out of `home`, and resets the desktop keys that
/// still hold Isle's values.
/// A key is Isle's when it holds a value any of `contexts` renders, so undo needs no record of
/// the appearance it was written for.
pub fn undo(templates: &Path, home: &Home, contexts: &[Context], desktop: &mut dyn Desktop) {
    let paths = Paths::of(home);
    let current = desktop
        .get("org.gnome.desktop.interface", "gtk-theme")
        .map(|v| unquote(&v).to_owned())
        .unwrap_or_default();
    let contexts: Vec<Context> = contexts
        .iter()
        .map(|c| {
            let mut c = c.clone();
            if current.starts_with("Isle-") {
                c.set("gtk-theme", &current);
            }
            c
        })
        .collect();
    let render_all = |name: &str| -> Vec<String> {
        contexts
            .iter()
            .filter_map(|c| rendered(templates, name, c).ok())
            .collect()
    };

    for text in render_all("gsettings") {
        for s in settings(&text) {
            if desktop
                .get(&s.schema, &s.key)
                .is_some_and(|n| same(&n, &s.value))
            {
                desktop.reset(&s.schema, &s.key);
            }
        }
    }
    for m in [Mode::Dark, Mode::Light] {
        for name in gtk3_names(m) {
            let path = Paths::theme(home, &name);
            if own::owner(&path) == Owner::Isle {
                let _ = std::fs::remove_dir_all(home.data.join("themes").join(&name));
            }
        }
    }
    for path in [
        &paths.gtk4,
        &paths.kitty,
        &paths.btop,
        &paths.zathura,
        &paths.fontconfig,
        &paths.cursor,
    ] {
        if own::owner(path) == Owner::Isle {
            let _ = std::fs::remove_file(path);
        }
    }
    if let Ok(entries) = std::fs::read_dir(&home.config) {
        for entry in entries.flatten() {
            let path = entry.path();
            let flags = path
                .file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.ends_with("-flags.conf"));
            if flags && own::owner(&path) == Owner::Isle {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    let _ = own::unblock(&paths.kitty_conf, "#");
    let _ = own::unblock(&paths.zathurarc, "#");
    let _ = own::unkeys(&paths.btop_conf, &[btop_key()], KeyStyle::Quoted);
    for (name, path) in [
        ("gtk-3.0/settings.ini", &paths.gtk3_settings),
        ("gtk-4.0/settings.ini", &paths.gtk4_settings),
        ("kdeglobals", &paths.kdeglobals),
    ] {
        let keys: Vec<Key> = render_all(name)
            .iter()
            .flat_map(|t| sections(t))
            .flat_map(|(_, k)| k)
            .collect();
        let _ = own::unkeys(path, &keys, KeyStyle::Ini);
    }
}

/// Every appearance Isle could have rendered at `text_scale`: each accent, mode and contrast.
pub fn every_context(source: &isle_tokens::Source, text_scale: f32) -> Vec<Context> {
    let mut out = Vec::new();
    for accent in source.accents() {
        for mode in [Mode::Dark, Mode::Light] {
            for increase_contrast in [false, true] {
                let appearance = isle_tokens::Appearance {
                    mode,
                    accent: accent.clone(),
                    increase_contrast,
                    text_scale,
                    ..isle_tokens::Appearance::default()
                };
                out.push(Context::new(source, &appearance));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;

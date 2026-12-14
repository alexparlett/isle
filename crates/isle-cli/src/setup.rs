//! `isle setup`: what a package cannot do, as steps that each check, apply and undo, with a
//! record of what each changed (`platform.md` Packaging and setup 3 and 4).

use std::{
    io::IsTerminal,
    path::{Path, PathBuf},
    process::{Command, ExitCode},
    time::UNIX_EPOCH,
};

use isle_state::{
    StateDir,
    domains::{Setup, SetupStep},
};

/// What greetd ran before Isle's greeter mode (`p14a-session.md` choice 2).
const TUIGREET: &str = "tuigreet --time --remember --remember-session --sessions /usr/share/wayland-sessions";

/// Isle's greeter, as greetd runs it (`p14b-greeter.md` choice 2), its output in the
/// journal as `isle-greeter`: greetd gives it the VT for stderr.
const GREETER: &str = "systemd-cat -t isle-greeter isle-compositor --greeter";

/// The greeter's command before its output went to the journal.
const GREETER_ON_VT: &str = "isle-compositor --greeter";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Who {
    Root,
    User,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Check {
    Due,
    Done,
    /// Nothing here for it to change.
    NotHere,
    /// It cannot be applied, and why.
    Blocked(String),
}

/// Where the steps look: the real system, or a test's directory standing in for it.
pub struct Env {
    pub root: PathBuf,
    pub config_home: PathBuf,
    /// Whether to ask the user manager to reload units after a change.
    pub reload: bool,
}

impl Env {
    fn system() -> Self {
        let config_home = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .unwrap_or_else(|| PathBuf::from(".config"));
        Self {
            root: PathBuf::from("/"),
            config_home,
            reload: true,
        }
    }

    fn at(&self, path: &str) -> PathBuf {
        self.root.join(path.trim_start_matches('/'))
    }

    fn reload_user_units(&self) {
        if self.reload {
            let _ = Command::new("systemctl")
                .args(["--user", "daemon-reload"])
                .status();
        }
    }
}

type Undo = std::collections::BTreeMap<String, String>;

pub struct Step {
    pub id: &'static str,
    pub who: Who,
    pub what: &'static str,
    pub check: fn(&Env) -> Check,
    pub apply: fn(&Env) -> Result<Undo, String>,
    pub undo: fn(&Env, &Undo) -> Result<(), String>,
}

pub const STEPS: &[Step] = &[
    Step {
        id: "greeter",
        who: Who::Root,
        what: "greetd's greeter is Isle's, with its own PAM services",
        check: greeter::check,
        apply: greeter::apply,
        undo: greeter::undo,
    },
    Step {
        id: "portals",
        who: Who::User,
        what: "your portals.conf applies under Hyprland only, as hyprland-portals.conf",
        check: portals::check,
        apply: portals::apply,
        undo: portals::undo,
    },
    Step {
        id: "files-folders",
        who: Who::User,
        what: "folders open in Files under Isle, in isle-mimeapps.list",
        check: files_folders::check,
        apply: files_folders::apply,
        undo: files_folders::undo,
    },
    Step {
        id: "store-appimages",
        who: Who::User,
        what: "AppImages open in Store under Isle, in isle-mimeapps.list",
        check: store_appimages::check,
        apply: store_appimages::apply,
        undo: store_appimages::undo,
    },
    Step {
        id: "ssh-agent",
        who: Who::User,
        what: "gcr's SSH agent starts with your sessions, its keys in the keyring",
        check: ssh_agent::check,
        apply: ssh_agent::apply,
        undo: ssh_agent::undo,
    },
];

mod greeter {
    use super::*;

    /// greetd's greeter and its two PAM services (`p14b-greeter.md` choices 2, 7 and 17).
    const KEYS: &[(&str, &str, &str)] = &[
        ("default_session", "command", GREETER),
        ("default_session", "service", "isle-greeter"),
        ("general", "service", "isle-greetd"),
    ];

    fn config(env: &Env) -> PathBuf {
        env.at("/etc/greetd/config.toml")
    }

    /// The user `isle setup` was run by, through sudo or pkexec.
    fn invoker() -> Option<(u32, String)> {
        let uid: u32 = std::env::var("SUDO_UID")
            .or_else(|_| std::env::var("PKEXEC_UID"))
            .ok()?
            .parse()
            .ok()?;
        // SAFETY: getpwuid's entry is read before any other call can replace it.
        let name = unsafe {
            let entry = libc::getpwuid(uid);
            (!entry.is_null()).then(|| {
                std::ffi::CStr::from_ptr((*entry).pw_name)
                    .to_string_lossy()
                    .into_owned()
            })
        }?;
        Some((uid, name))
    }

    /// Where the invoking user's session publishes the greeter's look.
    fn look_dir(env: &Env) -> Option<PathBuf> {
        let (_, name) = invoker()?;
        Some(env.at("/var/lib/isle/greeter").join(name))
    }

    /// The byte range of `key = …` in `[section]`, and its text.
    fn key_line<'a>(
        text: &'a str,
        section: &str,
        key: &str,
    ) -> Option<(std::ops::Range<usize>, &'a str)> {
        let mut offset = 0;
        let mut in_section = false;
        for line in text.split_inclusive('\n') {
            let trimmed = line.trim();
            if trimmed.starts_with('[') {
                in_section = trimmed == format!("[{section}]");
            } else if in_section
                && trimmed
                    .split_once('=')
                    .is_some_and(|(k, _)| k.trim() == key)
            {
                let end = offset + line.trim_end_matches('\n').len();
                return Some((offset..end, &text[offset..end]));
            }
            offset += line.len();
        }
        None
    }

    fn wanted(key: &str, value: &str) -> String {
        format!("{key} = \"{value}\"")
    }

    /// `text` with `key = value` in `[section]`, adding the line, and the section, it lacks.
    fn with_key(text: &str, section: &str, key: &str, value: &str) -> String {
        let line = wanted(key, value);
        if let Some((range, _)) = key_line(text, section, key) {
            let mut new = text.to_owned();
            new.replace_range(range, &line);
            return new;
        }
        let header = format!("[{section}]");
        let mut offset = 0;
        for l in text.split_inclusive('\n') {
            offset += l.len();
            if l.trim() == header {
                let mut new = text.to_owned();
                new.insert_str(offset, &format!("{line}\n"));
                return new;
            }
        }
        let mut new = text.to_owned();
        if !new.is_empty() && !new.ends_with('\n') {
            new.push('\n');
        }
        if !new.is_empty() {
            new.push('\n');
        }
        new.push_str(&format!("{header}\n{line}\n"));
        new
    }

    /// `text` without `[section]` when nothing is left in it, and the blank line before it.
    fn without_empty_section(text: &str, section: &str) -> String {
        let header = format!("[{section}]");
        let lines: Vec<&str> = text.split_inclusive('\n').collect();
        let Some(at) = lines.iter().position(|l| l.trim() == header) else {
            return text.to_owned();
        };
        let end = lines[at + 1..]
            .iter()
            .position(|l| l.trim().starts_with('['))
            .map_or(lines.len(), |i| at + 1 + i);
        if lines[at + 1..end].iter().any(|l| !l.trim().is_empty()) {
            return text.to_owned();
        }
        let start = if at > 0 && lines[at - 1].trim().is_empty() {
            at - 1
        } else {
            at
        };
        lines[..start].concat() + &lines[end..].concat()
    }

    fn undo_key(section: &str, key: &str) -> String {
        format!("{section}.{key}")
    }

    pub fn check(env: &Env) -> Check {
        let Ok(text) = std::fs::read_to_string(config(env)) else {
            return Check::NotHere;
        };
        let set = KEYS.iter().all(|(section, key, value)| {
            key_line(&text, section, key).is_some_and(|(_, l)| l == wanted(key, value))
        });
        let looks = look_dir(env).is_none_or(|d| d.is_dir());
        if set && looks {
            return Check::Done;
        }
        if !env.at("/usr/bin/isle-compositor").exists() {
            return Check::Blocked("isle-git is not installed".into());
        }
        if key_line(&text, "default_session", "command").is_none() {
            return Check::Blocked("greetd's config has no [default_session] command".into());
        }
        Check::Due
    }

    pub fn apply(env: &Env) -> Result<Undo, String> {
        let path = config(env);
        let mut text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let mut undo = Undo::new();
        let added: Vec<&str> = ["default_session", "general"]
            .into_iter()
            .filter(|s| !text.lines().any(|l| l.trim() == format!("[{s}]")))
            .collect();
        if !added.is_empty() {
            undo.insert("added".into(), added.join(","));
        }
        for (section, key, value) in KEYS {
            let old = key_line(&text, section, key).map(|(_, l)| l.to_owned());
            undo.insert(undo_key(section, key), old.unwrap_or_default());
            text = with_key(&text, section, key, value);
        }
        write(&path, &text)?;
        // greetd reads its config once, at its own start.
        println!(
            "         greetd takes the new greeter when it next starts: reboot, or \
             `sudo systemctl restart greetd`, which ends the session it is running"
        );
        if let Some(dir) = look_dir(env)
            && !dir.is_dir()
        {
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            if let Some((uid, _)) = invoker() {
                let c = std::ffi::CString::new(dir.as_os_str().as_encoded_bytes())
                    .map_err(|e| e.to_string())?;
                // SAFETY: a valid path; the gid is left as it is.
                if unsafe { libc::chown(c.as_ptr(), uid, u32::MAX) } != 0 {
                    return Err(format!("{}: {}", dir.display(), std::io::Error::last_os_error()));
                }
            }
            undo.insert("look".into(), dir.to_string_lossy().into_owned());
        }
        Ok(undo)
    }

    pub fn undo(env: &Env, undo: &Undo) -> Result<(), String> {
        let path = config(env);
        let mut text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        // P14a's record, from when the step chose tuigreet, holds the command alone.
        let keys: Vec<(&str, &str, &str)> = if undo.contains_key("command") {
            vec![("default_session", "command", TUIGREET)]
        } else {
            KEYS.to_vec()
        };
        for (section, key, value) in &keys {
            match key_line(&text, section, key) {
                Some((_, line))
                    if line == wanted(key, value) || line == wanted(key, GREETER_ON_VT) => {}
                _ => return Err("greetd's config has been changed since; left as it is".into()),
            }
        }
        for (section, key, _) in &keys {
            let old = undo
                .get(&undo_key(section, key))
                .or_else(|| undo.get(*key))
                .cloned()
                .unwrap_or_default();
            let (range, _) = key_line(&text, section, key).expect("checked above");
            if old.is_empty() {
                let end = (range.end + 1).min(text.len());
                text.replace_range(range.start..end, "");
            } else {
                text.replace_range(range, &old);
            }
        }
        for section in undo.get("added").map(|a| a.split(',')).into_iter().flatten() {
            text = without_empty_section(&text, section);
        }
        write(&path, &text)?;
        if let Some(dir) = undo.get("look") {
            let _ = std::fs::remove_dir_all(dir);
        }
        Ok(())
    }
}

mod portals {
    use super::*;

    fn paths(env: &Env) -> (PathBuf, PathBuf) {
        let dir = env.config_home.join("xdg-desktop-portal");
        (dir.join("portals.conf"), dir.join("hyprland-portals.conf"))
    }

    pub fn check(env: &Env) -> Check {
        let (mine, hyprland) = paths(env);
        match (mine.exists(), hyprland.exists()) {
            (true, true) => Check::Blocked(
                "both portals.conf and hyprland-portals.conf exist; merge them by hand".into(),
            ),
            (true, false) => Check::Due,
            (false, true) => Check::Done,
            (false, false) => Check::NotHere,
        }
    }

    pub fn apply(env: &Env) -> Result<Undo, String> {
        let (mine, hyprland) = paths(env);
        std::fs::rename(&mine, &hyprland).map_err(|e| e.to_string())?;
        Ok(Undo::new())
    }

    pub fn undo(env: &Env, _: &Undo) -> Result<(), String> {
        let (mine, hyprland) = paths(env);
        if mine.exists() {
            return Err("a new portals.conf has been written since; left as it is".into());
        }
        std::fs::rename(&hyprland, &mine).map_err(|e| e.to_string())
    }
}

mod files_folders {
    use super::*;

    const LINE: &str = "inode/directory=io.github.alexparlett.Isle.Files.desktop";
    const GROUP: &str = "[Default Applications]";

    fn list(env: &Env) -> PathBuf {
        env.config_home.join("isle-mimeapps.list")
    }

    pub fn check(env: &Env) -> Check {
        if !env.at("usr/share/applications/io.github.alexparlett.Isle.Files.desktop").exists() {
            return Check::NotHere;
        }
        match std::fs::read_to_string(list(env)) {
            Ok(text) if text.lines().any(|l| l.trim() == LINE) => Check::Done,
            _ => Check::Due,
        }
    }

    /// `text` with folders given to Files under its `[Default Applications]`.
    fn with_line(text: &str) -> String {
        let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
        lines.retain(|l| !l.trim_start().starts_with("inode/directory="));
        match lines.iter().position(|l| l.trim() == GROUP) {
            Some(at) => lines.insert(at + 1, LINE.into()),
            None => {
                if lines.last().is_some_and(|l| !l.trim().is_empty()) {
                    lines.push(String::new());
                }
                lines.push(GROUP.into());
                lines.push(LINE.into());
            }
        }
        lines.join("\n") + "\n"
    }

    pub fn apply(env: &Env) -> Result<Undo, String> {
        let path = list(env);
        let before = std::fs::read_to_string(&path).ok();
        std::fs::create_dir_all(&env.config_home).map_err(|e| e.to_string())?;
        write(&path, &with_line(before.as_deref().unwrap_or("")))?;
        let mut undo = Undo::new();
        if let Some(before) = before {
            undo.insert("before".into(), before);
        }
        Ok(undo)
    }

    pub fn undo(env: &Env, undo: &Undo) -> Result<(), String> {
        let path = list(env);
        match undo.get("before") {
            Some(before) => write(&path, before),
            None => std::fs::remove_file(&path).map_err(|e| e.to_string()),
        }
    }
}

mod store_appimages {
    use super::*;

    const STORE: &str = "io.github.alexparlett.Isle.Store.desktop";
    const TYPES: [&str; 2] = ["application/vnd.appimage", "application/x-iso9660-appimage"];
    const GROUP: &str = "[Default Applications]";

    fn list(env: &Env) -> PathBuf {
        env.config_home.join("isle-mimeapps.list")
    }

    fn lines() -> Vec<String> {
        TYPES.iter().map(|t| format!("{t}={STORE}")).collect()
    }

    pub fn check(env: &Env) -> Check {
        if !env.at(&format!("usr/share/applications/{STORE}")).exists() {
            return Check::NotHere;
        }
        match std::fs::read_to_string(list(env)) {
            Ok(text) if lines().iter().all(|want| text.lines().any(|l| l.trim() == want)) => Check::Done,
            _ => Check::Due,
        }
    }

    /// `text` with AppImages given to Store under its `[Default Applications]`.
    fn with_lines(text: &str) -> String {
        let mut out: Vec<String> = text.lines().map(str::to_owned).collect();
        out.retain(|l| !TYPES.iter().any(|t| l.trim_start().starts_with(&format!("{t}="))));
        let at = match out.iter().position(|l| l.trim() == GROUP) {
            Some(at) => at + 1,
            None => {
                if out.last().is_some_and(|l| !l.trim().is_empty()) {
                    out.push(String::new());
                }
                out.push(GROUP.into());
                out.len()
            }
        };
        for (i, line) in lines().into_iter().enumerate() {
            out.insert(at + i, line);
        }
        out.join("\n") + "\n"
    }

    pub fn apply(env: &Env) -> Result<Undo, String> {
        let path = list(env);
        let before = std::fs::read_to_string(&path).ok();
        std::fs::create_dir_all(&env.config_home).map_err(|e| e.to_string())?;
        write(&path, &with_lines(before.as_deref().unwrap_or("")))?;
        let mut undo = Undo::new();
        if let Some(before) = before {
            undo.insert("before".into(), before);
        }
        Ok(undo)
    }

    pub fn undo(env: &Env, undo: &Undo) -> Result<(), String> {
        let path = list(env);
        match undo.get("before") {
            Some(before) => write(&path, before),
            None => std::fs::remove_file(&path).map_err(|e| e.to_string()),
        }
    }
}

mod ssh_agent {
    use super::*;

    const UNIT: &str = "gcr-ssh-agent.socket";

    fn unit(env: &Env) -> PathBuf {
        env.at("/usr/lib/systemd/user").join(UNIT)
    }

    /// The link `systemctl --user enable` makes, from the socket's `WantedBy`.
    fn wants(env: &Env) -> PathBuf {
        env.config_home.join("systemd/user/sockets.target.wants").join(UNIT)
    }

    fn enabled_globally(env: &Env) -> bool {
        ["/etc/systemd/user/sockets.target.wants", "/usr/lib/systemd/user/sockets.target.wants"]
            .iter()
            .any(|d| std::fs::symlink_metadata(env.at(d).join(UNIT)).is_ok())
    }

    pub fn check(env: &Env) -> Check {
        if !unit(env).exists() {
            return Check::NotHere;
        }
        if std::fs::symlink_metadata(wants(env)).is_ok() || enabled_globally(env) {
            Check::Done
        } else {
            Check::Due
        }
    }

    pub fn apply(env: &Env) -> Result<Undo, String> {
        let link = wants(env);
        std::fs::create_dir_all(link.parent().unwrap()).map_err(|e| e.to_string())?;
        std::os::unix::fs::symlink(unit(env), &link).map_err(|e| e.to_string())?;
        env.reload_user_units();
        if env.reload {
            let _ = Command::new("systemctl").args(["--user", "start", UNIT]).status();
        }
        Ok(Undo::new())
    }

    pub fn undo(env: &Env, _: &Undo) -> Result<(), String> {
        let link = wants(env);
        if std::fs::read_link(&link).is_ok_and(|t| t == unit(env)) {
            if env.reload {
                let _ = Command::new("systemctl").args(["--user", "stop", UNIT]).status();
            }
            std::fs::remove_file(&link).map_err(|e| e.to_string())?;
            let _ = std::fs::remove_dir(link.parent().unwrap());
            env.reload_user_units();
        }
        Ok(())
    }
}

/// Written beside and renamed over, keeping the old file's mode.
fn write(path: &Path, text: &str) -> Result<(), String> {
    let next = path.with_extension("isle-new");
    std::fs::write(&next, text).map_err(|e| e.to_string())?;
    if let Ok(meta) = std::fs::metadata(path) {
        let _ = std::fs::set_permissions(&next, meta.permissions());
    }
    std::fs::rename(&next, path).map_err(|e| e.to_string())
}

fn records(who: Who) -> StateDir {
    match who {
        Who::Root => StateDir::new("/var/lib/isle"),
        Who::User => StateDir::new(StateDir::default_dir()),
    }
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Applies the named steps of `who`, recording each.
fn apply_steps(env: &Env, who: Who, ids: &[&str], dir: &StateDir) -> bool {
    let (mut record, _) = dir.load::<Setup>();
    let mut ok = true;
    for step in STEPS.iter().filter(|s| s.who == who && ids.contains(&s.id)) {
        match (step.apply)(env) {
            Ok(mut undo) => {
                println!("done     {:<8} {}", step.id, step.what);
                // Applied again: what was there before the first apply is what undo restores.
                if let Some(earlier) = record.steps.get(step.id) {
                    undo.extend(earlier.undo.clone());
                }
                let applied_at = now();
                record
                    .steps
                    .insert(step.id.to_owned(), SetupStep { applied_at, undo });
            }
            Err(err) => {
                eprintln!("failed   {:<8} {err}", step.id);
                ok = false;
            }
        }
    }
    if let Err(err) = dir.save(&record) {
        eprintln!("isle setup: cannot keep the record of what it did: {err}");
        ok = false;
    }
    ok
}

/// Undoes every recorded step of `who`.
fn undo_steps(env: &Env, who: Who, dir: &StateDir) -> bool {
    let (mut record, _) = dir.load::<Setup>();
    let mut ok = true;
    // A step this Isle no longer has cannot be undone; its record goes.
    let gone: Vec<String> = record
        .steps
        .keys()
        .filter(|id| !STEPS.iter().any(|s| s.id == id.as_str()))
        .cloned()
        .collect();
    for id in gone {
        println!("skipped  {id:<8} Isle no longer has this step");
        record.steps.remove(&id);
    }
    for step in STEPS.iter().rev().filter(|s| s.who == who) {
        let Some(done) = record.steps.get(step.id) else {
            continue;
        };
        match (step.undo)(env, &done.undo) {
            Ok(()) => {
                println!("undone   {:<8} {}", step.id, step.what);
                record.steps.remove(step.id);
            }
            Err(err) => {
                eprintln!("kept     {:<8} {err}", step.id);
                ok = false;
            }
        }
    }
    if let Err(err) = dir.save(&record) {
        eprintln!("isle setup: cannot keep the record of what it did: {err}");
        ok = false;
    }
    ok
}

/// Takes away the files, blocks and keys the compositor wrote to theme installed apps.
fn undo_theme(env: &Env) {
    let Some(home) = isle_theme::Home::from_env() else {
        return;
    };
    let tokens = env.config_home.join("isle/tokens.kdl");
    let source = std::fs::read_to_string(&tokens)
        .ok()
        .and_then(|t| isle_tokens::Source::with_user(&t, &tokens).ok())
        .map_or_else(isle_tokens::Source::shipped, |(s, _)| s);
    let contexts = isle_theme::every_context(&source, 1.0);
    let templates = std::path::Path::new(isle_theme::TEMPLATES);
    isle_theme::undo(templates, &home, &contexts, &mut isle_theme::System);
    println!("undone   {:<8} installed apps' theme files", "theme");
}

/// The root half, run again through sudo or pkexec with the steps to act on.
fn escalate(action: &str, ids: &[&str]) -> bool {
    let Ok(exe) = std::env::current_exe() else {
        eprintln!("isle setup: cannot find its own program to run as root");
        return false;
    };
    let through = if std::io::stdin().is_terminal() {
        "sudo"
    } else {
        "pkexec"
    };
    Command::new(through)
        .arg(exe)
        .args(["setup", "--as-root", action])
        .args(ids)
        .status()
        .is_ok_and(|s| s.success())
}

pub fn run(check_only: bool, undo: bool, as_root: &[String]) -> ExitCode {
    let env = Env::system();
    if let Some((action, ids)) = as_root.split_first() {
        if unsafe { libc::geteuid() } != 0 {
            eprintln!("isle setup: --as-root is for the root half, run through sudo or pkexec");
            return ExitCode::FAILURE;
        }
        let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
        let dir = records(Who::Root);
        let ok = match action.as_str() {
            "apply" => apply_steps(&env, Who::Root, &ids, &dir),
            "undo" => undo_steps(&env, Who::Root, &dir),
            _ => false,
        };
        return if ok {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }

    if undo {
        undo_theme(&env);
        let user = undo_steps(&env, Who::User, &records(Who::User));
        let (root_record, _) = records(Who::Root).load::<Setup>();
        let root = root_record.steps.is_empty() || escalate("undo", &[]);
        return if user && root {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        };
    }

    let mut due: Vec<&Step> = Vec::new();
    for step in STEPS {
        let check = (step.check)(&env);
        let label = match &check {
            Check::Due => "due",
            Check::Done => "done",
            Check::NotHere => "not here",
            Check::Blocked(_) => "blocked",
        };
        println!("{label:<8} {:<8} {}", step.id, step.what);
        if let Check::Blocked(why) = &check {
            println!("{:<17} {why}", "");
        }
        if check == Check::Due {
            due.push(step);
        }
    }
    if check_only || due.is_empty() {
        return ExitCode::SUCCESS;
    }
    let ids = |who: Who| -> Vec<&str> {
        due.iter()
            .filter(|s| s.who == who)
            .map(|s| s.id)
            .collect()
    };
    let user = ids(Who::User);
    let root = ids(Who::Root);
    let mut ok = user.is_empty() || apply_steps(&env, Who::User, &user, &records(Who::User));
    if !root.is_empty() {
        ok &= escalate("apply", &root);
    }
    if ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("isle-setup-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn env(&self) -> Env {
            Env {
                root: self.0.join("root"),
                config_home: self.0.join("config"),
                reload: false,
            }
        }

        fn put(&self, path: &str, text: &str) -> PathBuf {
            let path = self.0.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, text).unwrap();
            path
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn step(id: &str) -> &'static Step {
        STEPS.iter().find(|s| s.id == id).unwrap()
    }

    /// Applies and undoes `id`, checking it is due before, done between, and that undo puts
    /// every byte back.
    fn round_trip(scratch: &Scratch, id: &str, files: &[&PathBuf]) {
        let env = scratch.env();
        let step = step(id);
        let before: Vec<Option<String>> = files
            .iter()
            .map(|p| std::fs::read_to_string(p).ok())
            .collect();
        assert_eq!((step.check)(&env), Check::Due);
        let undo = (step.apply)(&env).unwrap();
        assert_eq!((step.check)(&env), Check::Done);
        (step.undo)(&env, &undo).unwrap();
        let after: Vec<Option<String>> = files
            .iter()
            .map(|p| std::fs::read_to_string(p).ok())
            .collect();
        assert_eq!(before, after);
        assert_eq!((step.check)(&env), Check::Due);
    }

    #[test]
    fn the_greeter_becomes_isles_and_comes_back() {
        let scratch = Scratch::new("greeter");
        let before = format!(
            "[terminal]\nvt = 1\n\n[default_session]\ncommand = \"{TUIGREET}\"\nuser = \"greeter\"\n"
        );
        let config = scratch.put("root/etc/greetd/config.toml", &before);
        assert!(matches!(
            (step("greeter").check)(&scratch.env()),
            Check::Blocked(_)
        ));
        scratch.put("root/usr/bin/isle-compositor", "");
        let env = scratch.env();
        assert_eq!((step("greeter").check)(&env), Check::Due);
        (step("greeter").apply)(&env).unwrap();
        let text = std::fs::read_to_string(&config).unwrap();
        assert!(text.starts_with("[terminal]\nvt = 1\n"), "{text}");
        assert!(
            text.contains(&format!(
                "[default_session]\nservice = \"isle-greeter\"\ncommand = \"{GREETER}\"\nuser = \"greeter\"\n"
            )),
            "{text}"
        );
        assert!(text.ends_with("\n[general]\nservice = \"isle-greetd\"\n"), "{text}");
        assert_eq!((step("greeter").check)(&env), Check::Done);
        std::fs::write(&config, &before).unwrap();
        round_trip(&scratch, "greeter", &[&config]);
    }

    #[test]
    fn p14as_tuigreet_record_still_undoes() {
        let scratch = Scratch::new("greeter-p14a");
        let config = scratch.put(
            "root/etc/greetd/config.toml",
            &format!("[default_session]\ncommand = \"{TUIGREET}\"\n"),
        );
        let undo = Undo::from([("command".to_owned(), "command = \"agreety\"".to_owned())]);
        (step("greeter").undo)(&scratch.env(), &undo).unwrap();
        assert_eq!(
            std::fs::read_to_string(&config).unwrap(),
            "[default_session]\ncommand = \"agreety\"\n"
        );
    }

    #[test]
    fn the_greeter_on_the_vt_moves_to_the_journal_and_undo_still_finds_tuigreet() {
        let scratch = Scratch::new("greeter-vt");
        let before = format!(
            "[terminal]\nvt = 1\n\n[default_session]\ncommand = \"{TUIGREET}\"\nuser = \"greeter\"\n"
        );
        let config = scratch.put("root/etc/greetd/config.toml", &before);
        scratch.put("root/usr/bin/isle-compositor", "");
        let env = scratch.env();
        let dir = StateDir::new(scratch.0.join("state"));
        assert!(apply_steps(&env, Who::Root, &["greeter"], &dir));
        let on_vt = std::fs::read_to_string(&config)
            .unwrap()
            .replace(GREETER, GREETER_ON_VT);
        std::fs::write(&config, &on_vt).unwrap();
        assert_eq!((step("greeter").check)(&env), Check::Due);
        assert!(apply_steps(&env, Who::Root, &["greeter"], &dir));
        assert!(std::fs::read_to_string(&config).unwrap().contains(GREETER));
        assert!(undo_steps(&env, Who::Root, &dir));
        assert_eq!(std::fs::read_to_string(&config).unwrap(), before);
    }

    #[test]
    fn the_greeter_on_the_vt_undoes_without_applying_again() {
        let scratch = Scratch::new("greeter-vt-undo");
        let before = "[default_session]\ncommand = \"agreety\"\n";
        let config = scratch.put("root/etc/greetd/config.toml", before);
        scratch.put("root/usr/bin/isle-compositor", "");
        let env = scratch.env();
        let undo = (step("greeter").apply)(&env).unwrap();
        let on_vt = std::fs::read_to_string(&config)
            .unwrap()
            .replace(GREETER, GREETER_ON_VT);
        std::fs::write(&config, &on_vt).unwrap();
        (step("greeter").undo)(&env, &undo).unwrap();
        assert_eq!(std::fs::read_to_string(&config).unwrap(), before);
    }

    #[test]
    fn the_greeter_is_left_alone_once_changed_by_hand() {
        let scratch = Scratch::new("greeter-hand");
        let config = scratch.put("root/etc/greetd/config.toml", "[default_session]\ncommand = \"x\"\n");
        scratch.put("root/usr/bin/isle-compositor", "");
        let env = scratch.env();
        let undo = (step("greeter").apply)(&env).unwrap();
        let mine = "[default_session]\ncommand = \"mine\"\n";
        std::fs::write(&config, mine).unwrap();
        assert!((step("greeter").undo)(&env, &undo).is_err());
        assert_eq!(std::fs::read_to_string(&config).unwrap(), mine);
    }

    #[test]
    fn v1s_portals_file_moves_to_hyprlands_name_and_back() {
        let scratch = Scratch::new("portals");
        let mine = scratch.put(
            "config/xdg-desktop-portal/portals.conf",
            "[preferred]\ndefault=hyprland;gtk\n",
        );
        let hyprland = scratch.0.join("config/xdg-desktop-portal/hyprland-portals.conf");
        round_trip(&scratch, "portals", &[&mine, &hyprland]);
        scratch.put("config/xdg-desktop-portal/hyprland-portals.conf", "");
        assert!(matches!(
            (step("portals").check)(&scratch.env()),
            Check::Blocked(_)
        ));
    }

    #[test]
    fn folders_go_to_files_only_where_it_is_installed_and_come_back() {
        let scratch = Scratch::new("files-folders");
        assert_eq!((step("files-folders").check)(&scratch.env()), Check::NotHere);
        scratch.put("root/usr/share/applications/io.github.alexparlett.Isle.Files.desktop", "");
        let list = scratch.0.join("config/isle-mimeapps.list");
        round_trip(&scratch, "files-folders", &[&list]);
        scratch.put("config/isle-mimeapps.list", "[Default Applications]\ninode/directory=org.gnome.Nautilus.desktop\ntext/plain=zed.desktop\n");
        round_trip(&scratch, "files-folders", &[&list]);
    }

    #[test]
    fn appimages_go_to_store_only_where_it_is_installed_and_come_back() {
        let scratch = Scratch::new("store-appimages");
        assert_eq!((step("store-appimages").check)(&scratch.env()), Check::NotHere);
        scratch.put("root/usr/share/applications/io.github.alexparlett.Isle.Store.desktop", "");
        let list = scratch.0.join("config/isle-mimeapps.list");
        round_trip(&scratch, "store-appimages", &[&list]);
        scratch.put("config/isle-mimeapps.list", "[Default Applications]\ninode/directory=io.github.alexparlett.Isle.Files.desktop\napplication/vnd.appimage=it.mijorus.gearlever.desktop\n");
        round_trip(&scratch, "store-appimages", &[&list]);
    }

    #[test]
    fn the_ssh_agent_is_enabled_only_where_gcr_is_installed_and_not_already_on() {
        let scratch = Scratch::new("ssh-agent");
        assert_eq!((step("ssh-agent").check)(&scratch.env()), Check::NotHere);
        scratch.put("root/usr/lib/systemd/user/gcr-ssh-agent.socket", "[Socket]\n");
        let link = scratch.0.join("config/systemd/user/sockets.target.wants/gcr-ssh-agent.socket");
        round_trip(&scratch, "ssh-agent", &[&link]);
        assert!(!link.parent().unwrap().exists());
        scratch.put("root/etc/systemd/user/sockets.target.wants/gcr-ssh-agent.socket", "");
        assert_eq!((step("ssh-agent").check)(&scratch.env()), Check::Done);
    }

    #[test]
    fn a_record_undoes_only_what_it_did() {
        let scratch = Scratch::new("record");
        scratch.put("root/usr/lib/systemd/user/gcr-ssh-agent.socket", "[Socket]\n");
        let mine = scratch.put("config/xdg-desktop-portal/portals.conf", "x\n");
        let env = scratch.env();
        let dir = StateDir::new(scratch.0.join("state"));
        assert!(apply_steps(&env, Who::User, &["ssh-agent"], &dir));
        assert!(undo_steps(&env, Who::User, &dir));
        assert_eq!(std::fs::read_to_string(&mine).unwrap(), "x\n");
        assert!(dir.load::<Setup>().0.steps.is_empty());
    }

    #[test]
    fn a_recorded_step_isle_no_longer_has_is_dropped_by_undo() {
        let scratch = Scratch::new("gone");
        let dir = StateDir::new(scratch.0.join("state"));
        let mut record = Setup::default();
        record.steps.insert(
            "xremap".into(),
            SetupStep { applied_at: 1, undo: Undo::new() },
        );
        dir.save(&record).unwrap();
        assert!(undo_steps(&scratch.env(), Who::User, &dir));
        assert!(dir.load::<Setup>().0.steps.is_empty());
    }
}

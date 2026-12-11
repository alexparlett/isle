//! Which files Isle may write, and writing them (`platform.md` Theming 4): a file of its own,
//! a marked block in a file of the user's, or keys in a settings file.

use std::{
    io::Write,
    path::{Path, PathBuf},
};

/// The words every file Isle writes carries in its first lines.
pub const MARKER: &str = "Written by Isle";

/// What v1's renderer and installer put in the files they wrote; Isle takes these over.
pub const V1_MARKERS: [&str; 2] = [
    "Rendered from shell/theme/tokens.json by theme/render.py",
    "added by Isle",
];

const HEAD: usize = 3;

/// What became of one target.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Written,
    Unchanged,
    /// A file of the user's is where Isle's would go.
    Skipped(PathBuf),
}

/// Whose a file is, from its first lines.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Owner {
    Missing,
    Isle,
    V1,
    User,
}

pub fn owner(path: &Path) -> Owner {
    let Ok(text) = std::fs::read_to_string(path) else {
        return if path.exists() {
            Owner::User
        } else {
            Owner::Missing
        };
    };
    let head: String = text.lines().take(HEAD).collect::<Vec<_>>().join("\n");
    if head.contains(MARKER) {
        Owner::Isle
    } else if V1_MARKERS.iter().any(|m| head.contains(m)) {
        Owner::V1
    } else {
        Owner::User
    }
}

/// Replaces `path` through a temporary file and a rename, so a reader never sees half of it.
pub fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let temp = path.with_file_name(format!(".{name}.isle-new"));
    let mut file = std::fs::File::create(&temp)?;
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    std::fs::rename(&temp, path)
}

/// A whole file of Isle's: written where it is missing, Isle's or v1's.
pub fn file(path: &Path, text: &str) -> std::io::Result<Outcome> {
    match owner(path) {
        Owner::User => Ok(Outcome::Skipped(path.to_owned())),
        Owner::Isle if std::fs::read_to_string(path).is_ok_and(|t| t == text) => {
            Ok(Outcome::Unchanged)
        }
        _ => write_atomic(path, text).map(|()| Outcome::Written),
    }
}

/// Removes a file v1 rendered that nothing reads any more; the user's are left.
pub fn retire(path: &Path) -> std::io::Result<Outcome> {
    match owner(path) {
        Owner::V1 | Owner::Isle => std::fs::remove_file(path).map(|()| Outcome::Written),
        Owner::Missing => Ok(Outcome::Unchanged),
        Owner::User => Ok(Outcome::Skipped(path.to_owned())),
    }
}

fn begin(comment: &str) -> String {
    format!("{comment} {MARKER}: begin")
}

fn end(comment: &str) -> String {
    format!("{comment} {MARKER}: end")
}

/// A marked block of `body` lines in a file of the user's, which keeps everything else. A
/// file that already has every line of `body` outside a block needs none.
pub fn block(path: &Path, comment: &str, body: &[String]) -> std::io::Result<Outcome> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let (outside, inside) = split_block(&text, comment);
    let lines: Vec<&str> = outside.lines().map(str::trim).collect();
    if inside.is_none() && body.iter().all(|b| lines.contains(&b.trim())) {
        return Ok(Outcome::Unchanged);
    }
    let mut new = String::new();
    new.push_str(&begin(comment));
    new.push('\n');
    for line in body {
        new.push_str(line);
        new.push('\n');
    }
    new.push_str(&end(comment));
    new.push('\n');
    let joined = if outside.trim().is_empty() {
        new
    } else {
        format!("{new}\n{}", outside.trim_start_matches('\n'))
    };
    if joined == text {
        return Ok(Outcome::Unchanged);
    }
    write_atomic(path, &joined).map(|()| Outcome::Written)
}

/// `text` without Isle's block, and the block's lines if it had one.
fn split_block(text: &str, comment: &str) -> (String, Option<Vec<String>>) {
    let (b, e) = (begin(comment), end(comment));
    let mut outside = String::new();
    let mut inside: Option<Vec<String>> = None;
    let mut within = false;
    let mut after_block = false;
    for line in text.lines() {
        if line.trim() == b {
            within = true;
            inside = Some(Vec::new());
            continue;
        }
        if within && line.trim() == e {
            within = false;
            after_block = true;
            continue;
        }
        if within {
            inside.get_or_insert_with(Vec::new).push(line.to_owned());
        } else if after_block && line.trim().is_empty() && outside.is_empty() {
            // The blank line Isle put after its block.
        } else {
            outside.push_str(line);
            outside.push('\n');
        }
    }
    (outside, inside)
}

/// Takes Isle's block out of a file of the user's; a file left empty is removed.
pub fn unblock(path: &Path, comment: &str) -> std::io::Result<()> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Ok(());
    };
    let (outside, inside) = split_block(&text, comment);
    if inside.is_none() {
        return Ok(());
    }
    if outside.trim().is_empty() {
        std::fs::remove_file(path)
    } else {
        write_atomic(path, &outside)
    }
}

/// One key Isle sets in a settings file.
#[derive(Clone, Debug)]
pub struct Key {
    pub name: String,
    pub value: String,
    /// The values it may replace; empty means any.
    pub replaces: Vec<String>,
}

/// How a settings file writes a key: `name=value` or `name = "value"`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum KeyStyle {
    Ini,
    Quoted,
}

impl KeyStyle {
    fn parse(self, line: &str) -> Option<(String, String)> {
        let (k, v) = line.split_once('=')?;
        let v = v.trim();
        let v = match self {
            KeyStyle::Ini => v.to_owned(),
            KeyStyle::Quoted => v.trim_matches('"').to_owned(),
        };
        Some((k.trim().to_owned(), v))
    }

    fn line(self, name: &str, value: &str) -> String {
        match self {
            KeyStyle::Ini => format!("{name}={value}"),
            KeyStyle::Quoted => format!("{name} = \"{value}\""),
        }
    }
}

/// Sets `keys` in `section` (`None` for a file without sections), keeping every other line.
pub fn keys(
    path: &Path,
    section: Option<&str>,
    keys: &[Key],
    style: KeyStyle,
) -> std::io::Result<Outcome> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let header = section.map(|s| format!("[{s}]"));
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let in_section = |lines: &[String], i: usize| -> bool {
        let Some(h) = &header else { return true };
        let mut current = None;
        for line in &lines[..=i] {
            let t = line.trim();
            if t.starts_with('[') && t.ends_with(']') {
                current = Some(t.to_owned());
            }
        }
        current.as_deref() == Some(h.as_str())
    };
    for key in keys {
        let found = (0..lines.len()).find(|&i| {
            in_section(&lines, i)
                && style.parse(&lines[i]).is_some_and(|(k, _)| {
                    k == key.name && !lines[i].trim_start().starts_with(['#', ';'])
                })
        });
        match found {
            Some(i) => {
                let (_, current) = style.parse(&lines[i]).unwrap_or_default();
                if current != key.value
                    && (key.replaces.is_empty()
                        || key
                            .replaces
                            .iter()
                            .any(|r| r.eq_ignore_ascii_case(&current)))
                {
                    lines[i] = style.line(&key.name, &key.value);
                }
            }
            None => {
                let at = match &header {
                    None => lines.len(),
                    Some(h) => match lines.iter().position(|l| l.trim() == h) {
                        Some(start) => {
                            let next = lines[start + 1..]
                                .iter()
                                .position(|l| l.trim().starts_with('['))
                                .map_or(lines.len(), |p| start + 1 + p);
                            let mut at = next;
                            while at > start + 1 && lines[at - 1].trim().is_empty() {
                                at -= 1;
                            }
                            at
                        }
                        None => {
                            if !lines.is_empty()
                                && !lines.last().is_some_and(|l| l.trim().is_empty())
                            {
                                lines.push(String::new());
                            }
                            lines.push(h.clone());
                            lines.len()
                        }
                    },
                };
                lines.insert(at, style.line(&key.name, &key.value));
            }
        }
    }
    let mut new = lines.join("\n");
    new.push('\n');
    if new == text {
        return Ok(Outcome::Unchanged);
    }
    write_atomic(path, &new).map(|()| Outcome::Written)
}

/// Removes the keys whose value is still the one Isle set.
pub fn unkeys(path: &Path, keys: &[Key], style: KeyStyle) -> std::io::Result<()> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Ok(());
    };
    let kept: Vec<&str> = text
        .lines()
        .filter(|l| {
            !style
                .parse(l)
                .is_some_and(|(k, v)| keys.iter().any(|key| key.name == k && key.value == v))
        })
        .collect();
    // A section left with no keys goes too.
    let mut tidy: Vec<&str> = Vec::new();
    for (i, line) in kept.iter().enumerate() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') {
            let empty = kept[i + 1..]
                .iter()
                .take_while(|l| !l.trim().starts_with('['))
                .all(|l| l.trim().is_empty());
            if empty {
                continue;
            }
        }
        tidy.push(line);
    }
    while tidy.last().is_some_and(|l| l.trim().is_empty()) {
        tidy.pop();
    }
    if tidy.is_empty() {
        return std::fs::remove_file(path);
    }
    let mut new = tidy.join("\n");
    new.push('\n');
    if new != text {
        write_atomic(path, &new)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    pub struct Scratch(pub PathBuf);

    impl Scratch {
        pub fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("isle-theme-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_file_is_written_where_missing_isles_or_v1s_and_never_over_the_users() {
        let s = Scratch::new("file");
        let path = s.0.join("a.css");
        let ours = format!("/* {MARKER}. */\nbody\n");
        assert_eq!(file(&path, &ours).unwrap(), Outcome::Written);
        assert_eq!(file(&path, &ours).unwrap(), Outcome::Unchanged);
        std::fs::write(&path, format!("/* {} */\nold\n", V1_MARKERS[0])).unwrap();
        assert_eq!(owner(&path), Owner::V1);
        assert_eq!(file(&path, &ours).unwrap(), Outcome::Written);
        std::fs::write(&path, "mine\n").unwrap();
        assert_eq!(file(&path, &ours).unwrap(), Outcome::Skipped(path.clone()));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "mine\n");
        assert_eq!(retire(&path).unwrap(), Outcome::Skipped(path.clone()));
    }

    #[test]
    fn a_block_goes_first_in_the_users_file_and_comes_out_again() {
        let s = Scratch::new("block");
        let path = s.0.join("zathurarc");
        std::fs::write(&path, "set font \"x\"\n").unwrap();
        let body = vec!["include isle".to_string()];
        assert_eq!(block(&path, "#", &body).unwrap(), Outcome::Written);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with(&format!(
            "# {MARKER}: begin\ninclude isle\n# {MARKER}: end\n"
        )));
        assert!(text.ends_with("set font \"x\"\n"));
        assert_eq!(block(&path, "#", &body).unwrap(), Outcome::Unchanged);
        unblock(&path, "#").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "set font \"x\"\n");
    }

    #[test]
    fn a_line_already_there_needs_no_block_and_a_missing_file_gets_one() {
        let s = Scratch::new("present");
        let path = s.0.join("kitty.conf");
        std::fs::write(&path, "include isle.conf\nfont_size 11\n").unwrap();
        let body = vec!["include isle.conf".to_string()];
        assert_eq!(block(&path, "#", &body).unwrap(), Outcome::Unchanged);
        let fresh = s.0.join("new.conf");
        assert_eq!(block(&fresh, "#", &body).unwrap(), Outcome::Written);
        unblock(&fresh, "#").unwrap();
        assert!(!fresh.exists());
    }

    #[test]
    fn keys_are_set_in_their_section_and_others_kept() {
        let s = Scratch::new("keys");
        let path = s.0.join("settings.ini");
        std::fs::write(
            &path,
            "[Settings]\ngtk-theme-name=adw-gtk3-dark\ngtk-sound=1\n\n[Other]\nx=1\n",
        )
        .unwrap();
        let k = |n: &str, v: &str| Key {
            name: n.into(),
            value: v.into(),
            replaces: vec![],
        };
        let set = [
            k("gtk-theme-name", "Isle-dark"),
            k("gtk-font-name", "Inter 10"),
        ];
        assert_eq!(
            keys(&path, Some("Settings"), &set, KeyStyle::Ini).unwrap(),
            Outcome::Written
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[Settings]\ngtk-theme-name=Isle-dark\ngtk-sound=1\ngtk-font-name=Inter 10\n\n[Other]\nx=1\n"
        );
        assert_eq!(
            keys(&path, Some("Settings"), &set, KeyStyle::Ini).unwrap(),
            Outcome::Unchanged
        );
        unkeys(&path, &set, KeyStyle::Ini).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[Settings]\ngtk-sound=1\n\n[Other]\nx=1\n"
        );
    }

    #[test]
    fn a_key_with_allowed_values_leaves_the_users_choice() {
        let s = Scratch::new("btop");
        let path = s.0.join("btop.conf");
        let theme = Key {
            name: "color_theme".into(),
            value: "isle".into(),
            replaces: vec!["Default".into()],
        };
        std::fs::write(&path, "color_theme = \"Default\"\n").unwrap();
        keys(&path, None, std::slice::from_ref(&theme), KeyStyle::Quoted).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "color_theme = \"isle\"\n"
        );
        std::fs::write(&path, "color_theme = \"nord\"\n").unwrap();
        assert_eq!(
            keys(&path, None, std::slice::from_ref(&theme), KeyStyle::Quoted).unwrap(),
            Outcome::Unchanged
        );
    }

    #[test]
    fn a_new_section_is_added_at_the_end() {
        let s = Scratch::new("section");
        let path = s.0.join("kdeglobals");
        std::fs::write(&path, "[General]\nfont=x\n").unwrap();
        let k = Key {
            name: "BackgroundNormal".into(),
            value: "1,2,3".into(),
            replaces: vec![],
        };
        keys(&path, Some("Colors:Window"), &[k], KeyStyle::Ini).unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "[General]\nfont=x\n\n[Colors:Window]\nBackgroundNormal=1,2,3\n"
        );
    }
}

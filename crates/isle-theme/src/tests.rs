use std::collections::BTreeMap;

use isle_tokens::{Appearance, Source};

use super::*;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("isle-theme-t-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    /// A home whose system has adw-gtk3 and the cursor theme installed.
    fn home(&self) -> Home {
        let mut home = Home::at(&self.0);
        home.share = self.0.join("usr-share");
        for dir in [
            "themes/adw-gtk3/gtk-3.0",
            "themes/adw-gtk3-dark/gtk-3.0",
            "icons/Bibata-Modern-Classic",
        ] {
            std::fs::create_dir_all(home.share.join(dir)).unwrap();
        }
        std::fs::write(home.share.join("themes/adw-gtk3/gtk-3.0/gtk.css"), "").unwrap();
        std::fs::write(home.share.join("themes/adw-gtk3-dark/gtk-3.0/gtk.css"), "").unwrap();
        std::fs::write(
            home.share.join("icons/Bibata-Modern-Classic/index.theme"),
            "",
        )
        .unwrap();
        home
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[derive(Default)]
struct Fake {
    keys: BTreeMap<(String, String), String>,
    kitty: usize,
}

impl Desktop for Fake {
    fn get(&self, schema: &str, key: &str) -> Option<String> {
        self.keys.get(&(schema.into(), key.into())).cloned()
    }
    fn set(&mut self, schema: &str, key: &str, value: &str) -> Result<(), String> {
        self.keys.insert((schema.into(), key.into()), value.into());
        Ok(())
    }
    fn reset(&mut self, schema: &str, key: &str) {
        self.keys.remove(&(schema.into(), key.into()));
    }
    fn reload_kitty(&mut self) {
        self.kitty += 1;
    }
}

fn templates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/templates")
}

fn context(mode: Mode, accent: &str, contrast: bool) -> Context {
    let appearance = Appearance {
        mode,
        accent: accent.into(),
        increase_contrast: contrast,
        ..Appearance::default()
    };
    Context::new(&Source::shipped(), &appearance)
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

const FILES: [&str; 9] = [
    "gtk-3.0/gtk.css",
    "gtk-4.0/gtk.css",
    "gtk-4.0/colours.css",
    "kitty/isle.conf",
    "btop/isle.theme",
    "zathura/isle",
    "fontconfig/50-isle.conf",
    "cursor.theme",
    "flags.conf",
];

#[test]
fn every_template_renders_in_both_appearances_and_contrasts() {
    let mut names: Vec<String> = FILES.iter().map(|s| s.to_string()).collect();
    names.extend(
        [
            "gtk-3.0/settings.ini",
            "gtk-4.0/settings.ini",
            "kdeglobals",
            "gsettings",
        ]
        .map(String::from),
    );
    for mode in [Mode::Dark, Mode::Light] {
        for contrast in [false, true] {
            let mut c = context(mode, "green", contrast);
            c.set("gtk-theme", "Isle-dark");
            c.set("gtk3-base", "/usr/share/themes/adw-gtk3/gtk-3.0/gtk.css");
            glyphs(&templates(), &mut c).unwrap_or_else(|e| panic!("{e}"));
            for name in &names {
                let text = rendered(&templates(), name, &c).unwrap_or_else(|e| panic!("{e}"));
                assert!(!text.contains("{{") && !text.contains("}}"), "{name}");
            }
        }
    }
}

#[test]
fn every_whole_file_carries_the_marker_in_its_first_lines() {
    for name in FILES.iter().filter(|n| **n != "gtk-4.0/colours.css") {
        let text = template(&templates(), name).unwrap();
        let head: Vec<&str> = text.lines().take(3).collect();
        assert!(head.join("\n").contains(own::MARKER), "{name}");
    }
}

#[test]
fn a_fresh_home_gets_every_target_and_undo_takes_them_away() {
    let s = Scratch::new("fresh");
    let home = s.home();
    let mut desktop = Fake::default();
    let c = context(Mode::Dark, "blue", false);
    let flags = vec!["chromium".to_string(), "code".to_string()];
    let report = apply(&templates(), &home, &c, &flags, &mut desktop);
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    assert!(report.skipped.is_empty());

    let gtk4 = read(&home.config.join("gtk-4.0/gtk.css"));
    assert!(gtk4.contains("@media (prefers-color-scheme: dark)"));
    assert!(gtk4.contains("--window-bg-color: #1e1f23;"));
    assert!(gtk4.contains("--window-bg-color: #f6f6f7;"));
    let gtk3 = read(&home.data.join("themes/Isle-light/gtk-3.0/gtk.css"));
    assert!(gtk3.contains("usr-share/themes/adw-gtk3/gtk-3.0/gtk.css"));
    assert!(read(&home.data.join("themes/Isle-dark-2/gtk-3.0/gtk.css")).contains("adw-gtk3-dark"));
    assert!(
        read(&home.data.join("themes/Isle-light/gtk-3.0/assets/close.svg"))
            .contains("stroke='rgb(122,12,8)'")
    );
    assert!(
        read(&home.config.join("gtk-4.0/gtk.css"))
            .contains("url(\"data:image/svg+xml,<svg xmlns='http://www.w3.org/2000/svg'")
    );
    assert!(read(&home.config.join("gtk-3.0/settings.ini")).contains("gtk-theme-name=Isle-dark\n"));
    assert!(
        read(&home.config.join("kdeglobals"))
            .contains("[Colors:Window]\nBackgroundNormal=30,31,35\n")
    );
    assert!(read(&home.config.join("kitty/kitty.conf")).contains("include isle.conf"));
    assert!(read(&home.config.join("zathura/zathurarc")).contains("include isle"));
    assert_eq!(
        read(&home.config.join("btop/btop.conf")),
        "color_theme = \"isle\"\n"
    );
    assert!(read(&home.config.join("code-flags.conf")).contains("--ozone-platform=wayland"));
    assert!(read(&home.config.join("code-flags.conf")).contains("--enable-wayland-ime\n--wayland-text-input-version=3"));
    assert!(
        read(&home.home.join(".icons/default/index.theme"))
            .contains("Inherits=Bibata-Modern-Classic")
    );
    let get = |d: &Fake, k: &str| d.get("org.gnome.desktop.interface", k).unwrap();
    assert_eq!(get(&desktop, "gtk-theme"), "'Isle-dark'");
    assert_eq!(get(&desktop, "color-scheme"), "'prefer-dark'");
    assert_eq!(
        desktop
            .get("org.gnome.desktop.wm.preferences", "button-layout")
            .unwrap(),
        "'close,minimize,maximize:'"
    );
    assert_eq!(desktop.kitty, 1);

    let again = apply(&templates(), &home, &c, &flags, &mut desktop);
    assert!(again.written.is_empty(), "{:?}", again.written);
    assert_eq!(desktop.kitty, 1);

    undo(&templates(), &home, &[c.clone()], &mut desktop);
    assert!(desktop.keys.is_empty(), "{:?}", desktop.keys);
    let mut left = Vec::new();
    let mut stack = vec![
        home.config.clone(),
        home.data.clone(),
        home.home.join(".icons"),
    ];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in entries.flatten() {
            if e.path().is_dir() {
                stack.push(e.path());
            } else {
                left.push(e.path());
            }
        }
    }
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn an_accent_change_reloads_gtk3_through_the_other_spelling() {
    let s = Scratch::new("accent");
    let home = s.home();
    let mut desktop = Fake::default();
    apply(
        &templates(),
        &home,
        &context(Mode::Dark, "blue", false),
        &[],
        &mut desktop,
    );
    let theme = |d: &Fake| d.get("org.gnome.desktop.interface", "gtk-theme").unwrap();
    assert_eq!(theme(&desktop), "'Isle-dark'");
    apply(
        &templates(),
        &home,
        &context(Mode::Dark, "green", false),
        &[],
        &mut desktop,
    );
    assert_eq!(theme(&desktop), "'Isle-dark-2'");
    assert!(
        read(&home.config.join("gtk-3.0/settings.ini")).contains("gtk-theme-name=Isle-dark-2\n")
    );
    apply(
        &templates(),
        &home,
        &context(Mode::Dark, "green", false),
        &[],
        &mut desktop,
    );
    assert_eq!(theme(&desktop), "'Isle-dark-2'");
    apply(
        &templates(),
        &home,
        &context(Mode::Light, "green", false),
        &[],
        &mut desktop,
    );
    assert_eq!(theme(&desktop), "'Isle-light'");
}

#[test]
fn v1s_renders_are_taken_over_or_retired_and_the_users_files_left() {
    let s = Scratch::new("v1");
    let home = s.home();
    let v1 = format!("/* {}. Edit the tokens, not this. */\n", own::V1_MARKERS[0]);
    let put = |rel: &str, text: &str| {
        let p = home.config.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    };
    let gtk3 = put("gtk-3.0/gtk.css", &v1);
    let gtk4 = put("gtk-4.0/gtk.css", &v1);
    let kitty = put(
        "kitty/isle.conf",
        "# Rendered from shell/theme/tokens.json by theme/render.py.\n",
    );
    let conf = put("kitty/kitty.conf", "include isle.conf\nfont_size 12\n");
    let qt = put(
        "qt6ct/qt6ct.conf",
        "[Appearance]\ncolor_scheme_path=~/.config/qt6ct/colors/isle.conf\n",
    );
    let qt_colours = put("qt6ct/colors/isle.conf", "[ColorScheme]\n");
    let flags = put(
        "electron-flags.conf",
        "# Wayland; added by Isle.\n--ozone-platform=wayland\n",
    );
    let zathura = put("zathura/isle", "set default-bg \"#000000\"\n");
    let colours = put("gtk-4.0/colors.css", "@define-color x #000;\n");

    let report = apply(
        &templates(),
        &home,
        &context(Mode::Dark, "blue", false),
        &["electron".to_string()],
        &mut Fake::default(),
    );
    assert!(!gtk3.exists());
    assert!(read(&gtk4).contains(own::MARKER));
    assert!(read(&kitty).contains(own::MARKER));
    assert_eq!(read(&conf), "include isle.conf\nfont_size 12\n");
    assert!(!qt.exists() && !qt_colours.exists());
    assert!(read(&flags).contains(own::MARKER));
    assert_eq!(read(&zathura), "set default-bg \"#000000\"\n");
    assert!(colours.exists());
    assert_eq!(
        report.skipped,
        vec![("zathura".to_string(), zathura.clone())]
    );
    assert!(!home.config.join("zathura/zathurarc").exists());
}

#[test]
fn a_template_that_does_not_render_writes_nothing_for_its_target() {
    let s = Scratch::new("broken");
    let dir = s.0.join("templates");
    for name in FILES.iter().chain(&[
        "gtk-3.0/settings.ini",
        "gtk-4.0/settings.ini",
        "kdeglobals",
        "gsettings",
        "glyphs/close.svg",
        "glyphs/minimise.svg",
        "glyphs/zoom.svg",
    ]) {
        let to = dir.join(name);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(templates().join(name), &to).unwrap();
    }
    std::fs::write(
        dir.join("kitty/isle.conf"),
        "# Written by Isle\nbackground {{no-such}}\n",
    )
    .unwrap();
    let mut home = Home::at(&s.0.join("home"));
    home.share = s.0.join("usr-share");
    let report = apply(
        &dir,
        &home,
        &context(Mode::Dark, "blue", false),
        &[],
        &mut Fake::default(),
    );
    assert_eq!(report.failed.len(), 1);
    assert_eq!(report.failed[0].0, "kitty");
    assert!(!home.config.join("kitty/isle.conf").exists());
    assert!(home.config.join("btop/themes/isle.theme").exists());
}

#[test]
fn launchers_name_the_flags_files_they_read() {
    let electron = "#!/usr/bin/bash\nname=electron42\nflags_file=\"${XDG_CONFIG_HOME:-$HOME/.config}/${name}-flags.conf\"\nfallback_file=\"${XDG_CONFIG_HOME:-$HOME/.config}/electron-flags.conf\"\n";
    assert_eq!(
        readers(electron),
        vec!["electron42".to_string(), "electron".to_string()]
    );
    let app = "#!/bin/sh\nflags_file=\"${XDG_CONFIG_HOME:-${HOME}/.config}/chatgpt-flags.conf\"\n";
    assert_eq!(readers(app), vec!["chatgpt".to_string()]);
}

#[test]
fn without_adw_gtk3_or_the_cursor_theme_gtk_builds_on_adwaita_and_no_index_is_written() {
    let s = Scratch::new("bare");
    let mut home = Home::at(&s.0);
    home.share = s.0.join("usr-share");
    let report = apply(
        &templates(),
        &home,
        &context(Mode::Dark, "blue", false),
        &[],
        &mut Fake::default(),
    );
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    let gtk3 = read(&home.data.join("themes/Isle-dark/gtk-3.0/gtk.css"));
    assert!(gtk3.contains("resource:///org/gtk/libgtk/theme/Adwaita/gtk-contained-dark.css"));
    assert!(!home.home.join(".icons/default/index.theme").exists());

    // An index Isle wrote while the theme was installed goes when it is not.
    let index = home.home.join(".icons/default/index.theme");
    std::fs::create_dir_all(index.parent().unwrap()).unwrap();
    std::fs::write(&index, format!("# {}\n", own::MARKER)).unwrap();
    apply(
        &templates(),
        &home,
        &context(Mode::Dark, "blue", false),
        &[],
        &mut Fake::default(),
    );
    assert!(!index.exists());
}

#[test]
fn undo_finds_isles_keys_whatever_appearance_wrote_them() {
    let s = Scratch::new("any");
    let home = s.home();
    let mut desktop = Fake::default();
    apply(
        &templates(),
        &home,
        &context(Mode::Light, "pink", true),
        &[],
        &mut desktop,
    );
    undo(
        &templates(),
        &home,
        &every_context(&Source::shipped(), 1.0),
        &mut desktop,
    );
    assert!(desktop.keys.is_empty(), "{:?}", desktop.keys);
    assert!(!home.config.join("kdeglobals").exists());
    assert!(!home.config.join("gtk-3.0/settings.ini").exists());
}

//! Templates filled from the tokens: `{{name}}`, `{{name|filter}}` and `{{dark.name}}`.

use std::collections::BTreeMap;

use isle_tokens::{Appearance, Colour, Mode, Source};

/// The names a template may use for one appearance: every token, and the forms derived here.
pub type Names = BTreeMap<String, String>;

/// What a template is filled from: the current appearance, and each appearance by name.
#[derive(Clone, Debug)]
pub struct Context {
    pub current: Names,
    pub dark: Names,
    pub light: Names,
}

impl Context {
    pub fn new(source: &Source, appearance: &Appearance) -> Self {
        let named = |mode| {
            let mut a = appearance.clone();
            a.mode = mode;
            names(source, &a)
        };
        let dark = named(Mode::Dark);
        let light = named(Mode::Light);
        let current = match appearance.mode {
            Mode::Dark => dark.clone(),
            Mode::Light => light.clone(),
        };
        Self {
            current,
            dark,
            light,
        }
    }

    /// The same names with `mode` as the current appearance.
    pub fn for_mode(&self, mode: Mode) -> Self {
        let current = match mode {
            Mode::Dark => self.dark.clone(),
            Mode::Light => self.light.clone(),
        };
        Self {
            current,
            dark: self.dark.clone(),
            light: self.light.clone(),
        }
    }

    /// Sets `name` for the current appearance.
    pub fn set(&mut self, name: &str, value: &str) {
        self.current.insert(name.to_owned(), value.to_owned());
    }

    fn lookup(&self, name: &str) -> Option<(&Names, &str)> {
        let (names, key) = match name.split_once('.') {
            Some(("dark", key)) => (&self.dark, key),
            Some(("light", key)) => (&self.light, key),
            Some(_) => return None,
            None => (&self.current, name),
        };
        names.get(key).map(|v| (names, v.as_str()))
    }
}

/// Why a template could not be filled.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderError(pub String);

impl std::fmt::Display for RenderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// `template` with every placeholder filled. An unknown name or filter, or a brace pair left
/// over, fails the whole file.
pub fn render(template: &str, context: &Context) -> Result<String, RenderError> {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let end = after
            .find("}}")
            .ok_or_else(|| RenderError("a {{ is never closed".into()))?;
        out.push_str(&fill(after[..end].trim(), context)?);
        rest = &after[end + 2..];
    }
    out.push_str(rest);
    if out.contains("{{") || out.contains("}}") {
        return Err(RenderError("a brace pair is left after filling".into()));
    }
    Ok(out)
}

fn fill(placeholder: &str, context: &Context) -> Result<String, RenderError> {
    let (name, filter) = match placeholder.split_once('|') {
        Some((n, f)) => (n.trim(), Some(f.trim())),
        None => (placeholder, None),
    };
    let (names, value) = context
        .lookup(name)
        .ok_or_else(|| RenderError(format!("no token or name {name}")))?;
    let Some(filter) = filter else {
        return Ok(value.to_owned());
    };
    let (filter, over) = match filter.split_once(':') {
        Some((f, o)) => (f, o),
        None => (filter, "colour-window"),
    };
    let colour =
        || Colour::parse(value).ok_or_else(|| RenderError(format!("{name} is not a colour")));
    let ground = || {
        names
            .get(over)
            .and_then(|g| Colour::parse(g))
            .ok_or_else(|| RenderError(format!("{over} is not a colour to composite over")))
    };
    match filter {
        "hex" => Ok(hex(over_ground(colour()?, ground()?))),
        "rgb" => {
            let c = over_ground(colour()?, ground()?);
            Ok(format!("{},{},{}", c.r, c.g, c.b))
        }
        "rgba" => {
            let c = colour()?;
            Ok(format!("rgba({}, {}, {}, {})", c.r, c.g, c.b, trim(c.a)))
        }
        "alpha" => Ok(trim(colour()?.a)),
        other => Err(RenderError(format!("no filter {other}"))),
    }
}

/// `c` drawn over the opaque `ground`.
pub fn over_ground(c: Colour, ground: Colour) -> Colour {
    let ch = |f: u8, g: u8| (f as f32 * c.a + g as f32 * (1.0 - c.a)).round() as u8;
    Colour {
        r: ch(c.r, ground.r),
        g: ch(c.g, ground.g),
        b: ch(c.b, ground.b),
        a: 1.0,
    }
}

pub fn hex(c: Colour) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
}

fn trim(x: f32) -> String {
    let s = format!("{:.3}", x);
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// WCAG's contrast ratio between two opaque colours.
pub fn contrast(a: Colour, b: Colour) -> f32 {
    let lum = |c: Colour| {
        let lin = |v: u8| {
            let s = v as f32 / 255.0;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(c.r) + 0.7152 * lin(c.g) + 0.0722 * lin(c.b)
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// The ANSI colours used as text, with the ratio each needs on the background: Increase
/// Contrast raises them (`system/theming.md` Terminals).
fn term_targets(mode: Mode, raised: bool) -> Vec<(&'static str, f32)> {
    let text = if raised { 7.0 } else { 4.5 };
    let dim = if raised { 4.5 } else { 3.0 };
    let mut out = vec![("bright-black", dim)];
    for name in [
        "red",
        "green",
        "yellow",
        "blue",
        "magenta",
        "cyan",
        "bright-red",
        "bright-green",
        "bright-yellow",
        "bright-blue",
        "bright-magenta",
        "bright-cyan",
    ] {
        out.push((name, text));
    }
    match mode {
        Mode::Dark => out.extend([("white", text), ("bright-white", text)]),
        Mode::Light => out.push(("black", text)),
    }
    out
}

/// Every token for `appearance`, with the names templates need that no token holds.
pub fn names(source: &Source, appearance: &Appearance) -> Names {
    let mut n = source.values(appearance);
    let dark = appearance.mode == Mode::Dark;
    let colour = |n: &Names, k: &str| n.get(k).and_then(|v| Colour::parse(v));
    let set = |n: &mut Names, k: &str, v: String| {
        n.insert(k.to_owned(), v);
    };

    set(&mut n, "mode", if dark { "dark" } else { "light" }.into());
    set(
        &mut n,
        "gtk-theme",
        format!("Isle-{}", if dark { "dark" } else { "light" }),
    );
    set(&mut n, "prefer-dark", if dark { "1" } else { "0" }.into());
    set(&mut n, "prefer-dark-bool", dark.to_string());
    set(
        &mut n,
        "color-scheme",
        if dark { "prefer-dark" } else { "prefer-light" }.into(),
    );
    set(
        &mut n,
        "high-contrast",
        appearance.increase_contrast.to_string(),
    );
    set(
        &mut n,
        "enable-animations",
        (!appearance.reduce_motion).to_string(),
    );

    if let (Some(view), Some(accent)) = (colour(&n, "colour-view"), colour(&n, "colour-accent")) {
        let mix = n
            .get("selection-mix")
            .and_then(|m| m.parse::<f32>().ok())
            .unwrap_or(0.3);
        set(&mut n, "selection", hex(view.mix(accent, mix)));
    }
    if let Some(text) = n.get("colour-accent-text").cloned() {
        set(&mut n, "link", text);
    }
    if let Some(accent) = n.get("colour-accent").cloned() {
        set(&mut n, "focus-ring", accent);
    }
    // An inactive window's lights have an edge only with Increase Contrast, as Isle's do.
    let off_edge = if appearance.increase_contrast {
        n.get("colour-hairline-strong").cloned()
    } else {
        None
    };
    set(
        &mut n,
        "traffic-off-edge",
        off_edge.unwrap_or_else(|| "transparent".into()),
    );

    let first = |list: Option<&String>| {
        list.and_then(|l| l.split(',').next())
            .map(|f| f.trim().trim_matches('"').to_owned())
            .unwrap_or_default()
    };
    let sans = first(n.get("type-family"));
    let mono = first(n.get("type-mono"));
    set(&mut n, "font-sans", sans);
    set(&mut n, "font-mono", mono);
    let scale = appearance.text_scale.max(1.0);
    let size = |pt: f32| {
        let v = (pt * scale * 10.0).round() / 10.0;
        if v.fract() == 0.0 {
            format!("{}", v as i32)
        } else {
            format!("{v}")
        }
    };
    set(&mut n, "font-size", size(10.0));
    set(&mut n, "font-size-document", size(11.0));
    set(&mut n, "font-size-base", "10".into());
    set(&mut n, "font-size-document-base", "11".into());
    set(&mut n, "text-scale", format!("{scale:.2}"));

    let accent_name = match appearance.accent.as_str() {
        "graphite" => "slate",
        a @ ("blue" | "purple" | "pink" | "red" | "orange" | "yellow" | "green") => a,
        _ => "blue",
    };
    set(&mut n, "accent-name", accent_name.into());

    if let Some(ground) = colour(&n, "colour-window") {
        let text = colour(&n, "colour-text").unwrap_or(ground);
        for (name, target) in term_targets(appearance.mode, appearance.increase_contrast) {
            let key = format!("term-{name}");
            let Some(mut c) = colour(&n, &key) else {
                continue;
            };
            let mut step = 0;
            while contrast(c, ground) < target && step < 50 {
                c = c.mix(text, 0.04);
                step += 1;
            }
            set(&mut n, &key, hex(c));
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context(mode: Mode, contrast: bool) -> Context {
        let appearance = Appearance {
            mode,
            accent: "blue".into(),
            increase_contrast: contrast,
            ..Appearance::default()
        };
        Context::new(&Source::shipped(), &appearance)
    }

    #[test]
    fn names_fill_from_the_current_appearance_or_a_named_one() {
        let c = context(Mode::Dark, false);
        assert_eq!(render("{{colour-window}}", &c).unwrap(), "#1e1f23");
        assert_eq!(render("{{ light.colour-window }}", &c).unwrap(), "#f6f6f7");
        assert_eq!(
            render("{{gtk-theme}} {{light.gtk-theme}}", &c).unwrap(),
            "Isle-dark Isle-light"
        );
        assert_eq!(
            render("{{font-sans}} / {{font-mono}}", &c).unwrap(),
            "Inter / JetBrains Mono"
        );
    }

    #[test]
    fn filters_composite_alpha_over_a_surface() {
        let c = context(Mode::Dark, false);
        assert_eq!(render("{{colour-window|hex}}", &c).unwrap(), "#1e1f23");
        // text-2 is the text at 0.64 over the window.
        assert_eq!(render("{{colour-text-2|hex}}", &c).unwrap(), "#a6a7a9");
        assert_eq!(
            render("{{colour-text-2|hex:colour-view}}", &c).unwrap(),
            "#a3a4a7"
        );
        assert_eq!(render("{{colour-window|rgb}}", &c).unwrap(), "30,31,35");
        assert_eq!(render("{{colour-text-2|alpha}}", &c).unwrap(), "0.64");
        assert_eq!(
            render("{{colour-hairline|rgba}}", &c).unwrap(),
            "rgba(255, 255, 255, 0.09)"
        );
    }

    #[test]
    fn an_unknown_name_filter_or_left_brace_fails_the_file() {
        let c = context(Mode::Dark, false);
        assert!(render("{{no-such-token}}", &c).is_err());
        assert!(render("{{colour-window|shout}}", &c).is_err());
        assert!(render("{{font-sans|hex}}", &c).is_err());
        assert!(render("{{colour-window", &c).is_err());
        assert!(render("a }} b", &c).is_err());
        assert!(render("{{dusk.colour-window}}", &c).is_err());
    }

    #[test]
    fn terminal_colours_pass_their_ratio_and_more_under_increase_contrast() {
        for mode in [Mode::Dark, Mode::Light] {
            for raised in [false, true] {
                let c = context(mode, raised);
                let ground = Colour::parse(&c.current["colour-window"]).unwrap();
                for (name, target) in term_targets(mode, raised) {
                    let colour = Colour::parse(&c.current[&format!("term-{name}")]).unwrap();
                    let ratio = contrast(colour, ground);
                    assert!(ratio >= target, "{mode:?} {name} {ratio} < {target}");
                }
            }
        }
        // Without Increase Contrast the shipped palette is kept as it is.
        assert_eq!(context(Mode::Dark, false).current["term-red"], "#ff6961");
    }

    #[test]
    fn selection_is_the_accent_mixed_into_the_view() {
        let c = context(Mode::Dark, false);
        let view = Colour::parse("#17181b").unwrap();
        let accent = Colour::parse(&c.current["colour-accent"]).unwrap();
        assert_eq!(c.current["selection"], hex(view.mix(accent, 0.38)));
    }
}

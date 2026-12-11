//! The on-screen keyboard's keys: its rows, each key's legend in a keymap at a shift level,
//! and the accented forms a letter offers when held.

use xkbcommon::xkb::{self, Keysym, keysyms};

use crate::keyinfo::Role;

/// What a key on the on-screen keyboard does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Types the layout's symbol for this evdev code.
    Char(u32),
    /// A named key, sent by evdev code.
    Named(u32, Named),
    /// A modifier, latched rather than sent.
    Modifier(Role),
    /// The next layout.
    Globe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Named {
    Escape,
    Delete,
    Tab,
    CapsLock,
    Return,
    Space,
    Left,
    Right,
    Up,
    Down,
    Function(u8),
}

impl Named {
    /// The accessible name, as P1's copy gives it.
    pub fn name(self) -> String {
        match self {
            Named::Escape => "Escape".into(),
            Named::Delete => "Delete".into(),
            Named::Tab => "Tab".into(),
            Named::CapsLock => "Caps Lock".into(),
            Named::Return => "Return".into(),
            Named::Space => "Space".into(),
            Named::Left => "Left Arrow".into(),
            Named::Right => "Right Arrow".into(),
            Named::Up => "Up Arrow".into(),
            Named::Down => "Down Arrow".into(),
            Named::Function(n) => format!("F{n}"),
        }
    }
}

pub fn role_name(role: Role) -> &'static str {
    match role {
        Role::Cmd => "Command",
        Role::Option => "Option",
        Role::Ctrl => "Control",
        Role::Shift => "Shift",
        Role::Level3 | Role::Key => "",
    }
}

/// One key: what it does and its width in units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key {
    pub kind: Kind,
    pub units: f32,
}

pub const ESCAPE: u32 = 1;
pub const BACKSPACE: u32 = 14;
pub const TAB: u32 = 15;
pub const RETURN: u32 = 28;
pub const CAPS_LOCK: u32 = 58;
pub const SPACE: u32 = 57;
pub const LEFT: u32 = 105;
pub const RIGHT: u32 = 106;
pub const UP: u32 = 103;
pub const DOWN: u32 = 108;
/// The key left of 1.
pub const GRAVE: u32 = 41;
/// The ISO key left of Z.
pub const LESS_GREATER: u32 = 86;

/// Every row is this many units wide.
pub const ROW_UNITS: f32 = 14.5;

const fn key(kind: Kind, units: f32) -> Key {
    Key { kind, units }
}

const fn ch(code: u32) -> Key {
    key(Kind::Char(code), 1.0)
}

fn named(code: u32, named: Named, units: f32) -> Key {
    key(Kind::Named(code, named), units)
}

fn function_code(n: u8) -> u32 {
    match n {
        1..=10 => 58 + n as u32,
        11 => 87,
        _ => 88,
    }
}

/// What the rows hold: the layouts set, the function row, and whether the layout has a
/// key left of Z of its own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shape {
    pub globe: bool,
    pub function_row: bool,
    pub iso: bool,
}

/// The rows top to bottom, as P1's surface draws them.
pub fn rows(shape: Shape) -> Vec<Vec<Key>> {
    let mut rows = Vec::new();
    if shape.function_row {
        let mut row = vec![named(ESCAPE, Named::Escape, 2.5)];
        row.extend((1..=12).map(|n| named(function_code(n), Named::Function(n), 1.0)));
        rows.push(row);
    }
    let mut numbers = vec![if shape.function_row { ch(GRAVE) } else { named(ESCAPE, Named::Escape, 1.0) }];
    numbers.extend((2..=13).map(ch));
    numbers.push(named(BACKSPACE, Named::Delete, 1.5));
    rows.push(numbers);
    let mut top = vec![named(TAB, Named::Tab, 1.5)];
    top.extend((16..=27).map(ch));
    top.push(ch(43));
    rows.push(top);
    let mut home = vec![named(CAPS_LOCK, Named::CapsLock, 1.75)];
    home.extend((30..=40).map(ch));
    home.push(named(RETURN, Named::Return, 1.75));
    rows.push(home);
    let mut bottom = if shape.iso {
        vec![key(Kind::Modifier(Role::Shift), 1.25), ch(LESS_GREATER)]
    } else {
        vec![key(Kind::Modifier(Role::Shift), 2.25)]
    };
    bottom.extend((44..=53).map(ch));
    bottom.push(key(Kind::Modifier(Role::Shift), 2.25));
    rows.push(bottom);
    let mut last = Vec::new();
    if !shape.function_row {
        last.push(ch(GRAVE));
    }
    if shape.globe {
        last.push(key(Kind::Globe, 1.0));
        last.push(key(Kind::Modifier(Role::Ctrl), 1.0));
    } else {
        last.push(key(Kind::Modifier(Role::Ctrl), 2.0));
    }
    last.push(key(Kind::Modifier(Role::Option), 1.0));
    last.push(key(Kind::Modifier(Role::Cmd), 1.25));
    last.push(named(SPACE, Named::Space, if shape.function_row { 5.0 } else { 4.0 }));
    last.push(key(Kind::Modifier(Role::Cmd), 1.25));
    last.push(key(Kind::Modifier(Role::Option), 1.0));
    last.push(named(LEFT, Named::Left, 1.0));
    // Up over Down share one unit; the panel draws them as half-height keys.
    last.push(named(UP, Named::Up, 0.5));
    last.push(named(DOWN, Named::Down, 0.5));
    last.push(named(RIGHT, Named::Right, 1.0));
    rows.push(last);
    rows
}

/// The shift level a legend is read at.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Level {
    pub shift: bool,
    /// A Mac keyboard's Option: the key's third level.
    pub level3: bool,
    pub caps: bool,
    /// The layout, by index.
    pub group: u32,
}

/// Reads legends from a keymap.
pub struct Legends {
    keymap: xkb::Keymap,
}

impl Legends {
    pub fn new(keymap: xkb::Keymap) -> Self {
        Legends { keymap }
    }

    pub fn from_text(text: &str) -> Option<Self> {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        xkb::Keymap::new_from_string(
            &context,
            text.to_owned(),
            xkb::KEYMAP_FORMAT_TEXT_V1,
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        )
        .map(Self::new)
    }

    pub fn layouts(&self) -> u32 {
        self.keymap.num_layouts()
    }

    pub fn layout_name(&self, group: u32) -> String {
        self.keymap.layout_get_name(group).to_owned()
    }

    fn state(&self, level: Level) -> xkb::State {
        let mut state = xkb::State::new(&self.keymap);
        let mask = |name: &str| {
            let i = self.keymap.mod_get_index(name);
            if i == xkb::MOD_INVALID { 0 } else { 1 << i }
        };
        let mut depressed = 0;
        if level.shift {
            depressed |= mask(xkb::MOD_NAME_SHIFT);
        }
        if level.level3 {
            depressed |= mask("Mod5");
        }
        let locked = if level.caps { mask(xkb::MOD_NAME_CAPS) } else { 0 };
        state.update_mask(depressed, 0, locked, 0, 0, level.group);
        state
    }

    /// The symbol `code` types at `level`, as text; a dead key's mark stands alone.
    pub fn legend(&self, code: u32, level: Level) -> Option<String> {
        self.symbol(&self.state(level), code).map(|(text, _)| text)
    }

    fn symbol(&self, state: &xkb::State, code: u32) -> Option<(String, Keysym)> {
        let keycode = xkb::Keycode::new(code + 8);
        let sym = state.key_get_one_sym(keycode);
        if sym.raw() == keysyms::KEY_NoSymbol {
            return None;
        }
        if let Some(mark) = dead_mark(sym) {
            return Some((mark.to_string(), sym));
        }
        let text = state.key_get_utf8(keycode);
        let printable = text.chars().next().is_some_and(|c| !c.is_control());
        printable.then_some((text, sym))
    }

    /// Every character key's legend at `level`.
    pub fn all(&self, codes: impl IntoIterator<Item = u32>, level: Level) -> Vec<(u32, String)> {
        let state = self.state(level);
        codes
            .into_iter()
            .filter_map(|code| self.symbol(&state, code).map(|(text, _)| (code, text)))
            .collect()
    }

    /// Whether the ISO key left of Z types something no other key of the rows does, with
    /// or without Shift.
    pub fn has_iso_key(&self, group: u32) -> bool {
        let base = self.state(Level { group, ..Level::default() });
        let shifted = self.state(Level { group, shift: true, ..Level::default() });
        let Some((own, _)) = self.symbol(&base, LESS_GREATER) else {
            return false;
        };
        let shape = Shape { globe: false, function_row: false, iso: false };
        !rows(shape)
            .iter()
            .flatten()
            .filter_map(|k| match k.kind {
                Kind::Char(code) => Some(code),
                _ => None,
            })
            .any(|code| {
                [&base, &shifted]
                    .iter()
                    .any(|state| self.symbol(state, code).is_some_and(|(text, _)| text == own))
            })
    }

    /// The key and level that type `c` in layout `group`, base and Shift levels only.
    pub fn key_for(&self, c: char, group: u32) -> Option<(u32, bool)> {
        let codes: Vec<u32> = (1..=88).collect();
        for shift in [false, true] {
            let state = self.state(Level { shift, group, ..Level::default() });
            for &code in &codes {
                let keycode = xkb::Keycode::new(code + 8);
                let text = state.key_get_utf8(keycode);
                if text.chars().eq(std::iter::once(c)) {
                    return Some((code, shift));
                }
            }
        }
        None
    }
}

fn dead_mark(sym: Keysym) -> Option<char> {
    Some(match sym.raw() {
        keysyms::KEY_dead_grave => '`',
        keysyms::KEY_dead_acute => '´',
        keysyms::KEY_dead_circumflex => '^',
        keysyms::KEY_dead_tilde => '~',
        keysyms::KEY_dead_diaeresis => '¨',
        keysyms::KEY_dead_abovering => '˚',
        keysyms::KEY_dead_cedilla => '¸',
        keysyms::KEY_dead_caron => 'ˇ',
        keysyms::KEY_dead_macron => '¯',
        _ => return None,
    })
}

/// The accented forms a letter offers when held, as macOS's press and hold; none for
/// anything else.
pub fn accents(letter: &str) -> Vec<String> {
    let mut chars = letter.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else {
        return Vec::new();
    };
    let upper = c.is_uppercase();
    let lower = c.to_lowercase().next().unwrap_or(c);
    let forms: &[&str] = match lower {
        'a' => &["à", "á", "â", "ä", "æ", "ã", "å", "ā"],
        'c' => &["ç", "ć", "č"],
        'e' => &["è", "é", "ê", "ë", "ē", "ė", "ę"],
        'i' => &["î", "ï", "í", "ī", "į", "ì"],
        'l' => &["ł"],
        'n' => &["ñ", "ń"],
        'o' => &["ô", "ö", "ò", "ó", "œ", "ø", "ō", "õ"],
        's' => &["ß", "ś", "š"],
        'u' => &["û", "ü", "ù", "ú", "ū"],
        'y' => &["ÿ"],
        'z' => &["ž", "ź", "ż"],
        _ => &[],
    };
    forms
        .iter()
        .filter(|f| !(upper && **f == "ß"))
        .map(|f| if upper { f.to_uppercase() } else { (*f).to_owned() })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn legends(layout: &str, variant: &str) -> Legends {
        let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
        let keymap = xkb::Keymap::new_from_names(
            &context,
            "",
            "",
            layout,
            variant,
            None,
            xkb::KEYMAP_COMPILE_NO_FLAGS,
        )
        .unwrap();
        Legends::new(keymap)
    }

    #[test]
    fn every_row_is_the_same_width() {
        for globe in [false, true] {
            for function_row in [false, true] {
                for iso in [false, true] {
                    let shape = Shape { globe, function_row, iso };
                    for row in rows(shape) {
                        let units: f32 = row.iter().map(|k| k.units).sum();
                        assert_eq!(units, ROW_UNITS, "{shape:?}: {row:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_function_row_moves_escape_up_and_the_grave_key_into_its_place() {
        let rows = rows(Shape { function_row: true, ..Shape::default() });
        assert_eq!(rows.len(), 6);
        assert_eq!(rows[0][0].kind, Kind::Named(ESCAPE, Named::Escape));
        assert_eq!(rows[1][0].kind, Kind::Char(GRAVE));
        assert!(!rows[5].iter().any(|k| k.kind == Kind::Char(GRAVE)));
    }

    #[test]
    fn the_globe_shows_only_with_two_layouts_asked_for() {
        let one = rows(Shape::default());
        assert!(!one.iter().flatten().any(|k| k.kind == Kind::Globe));
        let two = rows(Shape { globe: true, ..Shape::default() });
        assert!(two.iter().flatten().any(|k| k.kind == Kind::Globe));
    }

    #[test]
    fn legends_follow_the_layout_and_its_shift_level() {
        let us = legends("us", "");
        assert_eq!(us.legend(16, Level::default()).as_deref(), Some("q"));
        assert_eq!(us.legend(16, Level { shift: true, ..Level::default() }).as_deref(), Some("Q"));
        assert_eq!(us.legend(3, Level { shift: true, ..Level::default() }).as_deref(), Some("@"));
        assert_eq!(us.legend(16, Level { caps: true, ..Level::default() }).as_deref(), Some("Q"));
        let de = legends("de", "");
        assert_eq!(de.legend(21, Level::default()).as_deref(), Some("z"), "QWERTZ");
        assert_eq!(de.legend(39, Level::default()).as_deref(), Some("ö"));
        let gb = legends("gb", "");
        assert_eq!(gb.legend(3, Level { shift: true, ..Level::default() }).as_deref(), Some("\""));
    }

    #[test]
    fn option_shows_a_mac_keyboards_third_level() {
        let gb = legends("gb", "mac");
        assert_eq!(gb.legend(4, Level { level3: true, ..Level::default() }).as_deref(), Some("#"));
    }

    #[test]
    fn a_second_layout_is_read_by_its_group() {
        let both = legends("us,de", "");
        assert_eq!(both.layouts(), 2);
        assert_eq!(both.legend(21, Level::default()).as_deref(), Some("y"));
        assert_eq!(both.legend(21, Level { group: 1, ..Level::default() }).as_deref(), Some("z"));
    }

    #[test]
    fn the_iso_key_shows_where_it_types_something_of_its_own() {
        assert!(legends("gb", "").has_iso_key(0));
        assert!(!legends("us", "").has_iso_key(0));
    }

    #[test]
    fn a_character_is_found_on_its_key_and_level() {
        let us = legends("us", "");
        assert_eq!(us.key_for('a', 0), Some((30, false)));
        assert_eq!(us.key_for('A', 0), Some((30, true)));
        assert_eq!(us.key_for('é', 0), None);
    }

    #[test]
    fn accents_are_offered_for_letters_and_follow_case() {
        assert_eq!(accents("e")[1], "é");
        assert_eq!(accents("E")[1], "É");
        assert!(accents("S").iter().all(|f| f != "ß"));
        assert!(accents("q").is_empty());
        assert!(accents("1").is_empty());
    }
}
